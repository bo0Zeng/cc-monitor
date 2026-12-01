//! 推演的内核：卡住 · 换号重写 · 周上限卡着的额度 · 推完还剩的，逐份照手算对得上。
//! `lib::rollout` 照 ctx 搭份数：空着的 5 小时窗用了才开（取到 10 分钟格）· 周窗在固定时刻重置 · 两窗同扣。只测动态，定价在 `editor_tests`。

use super::*;

/// 份数按列拼好、不接 [`Chain`] 的那一种推法。
fn rollout(pieces: &[Piece], others: &[Guard], w: &Walk) -> Raw {
    run(pieces, &[], others, w)
}

fn piece(who: &str, amt: f64, exp: i64, weekly: bool) -> Piece {
    Piece {
        amt,
        start: 0,
        exp,
        who: who.into(),
        weekly,
        late: false,
        chain: None,
    }
}

fn walk(mine: &str, at: Option<usize>, rho: f64, end: i64) -> Walk {
    Walk {
        m: 1.0,
        at,
        rho,
        share: None,
        mine: mine.into(),
        lump: 0.0,
        kfull: 500.0,
        grow: 0.0,
        cache: BTreeMap::new(),
        ttl: 3600,
        now: 0,
        end,
        steps: Vec::new(),
        warm: Vec::new(),
        hold: false,
        rejoin: false,
    }
}

/// 本会话守着 A 那份 600 tok、每分钟 60：10 分钟用完并进池子，池子里没有别的份 ⇒ 余下 50 分钟每分钟 60 全卡住。
#[test]
fn what_the_pool_cannot_serve_is_stuck() {
    let r = rollout(
        &[piece("A", 600.0, 1800, false)],
        &[],
        &walk("A", Some(0), 60.0, 3600),
    );
    assert_eq!(r.stuck, 3000.0);
    assert_eq!(r.rewrite, 0.0);
    assert!(r.weekly.is_empty() && r.left.is_empty(), "{r:?}");
}

/// 本会话在池子里用 A（10 分钟后作废），A 作废时换到 B：整段重写 500 记进重写、也从 B 里扣；B 是周上限卡着的 ⇒ 重写与之后用的都记在 B 的周额度上；
/// A 作废时剩 400、B 推完剩 8900，都列在 `left`。
#[test]
fn a_switch_rewrites_and_is_paid_from_the_new_piece() {
    let r = rollout(
        &[
            piece("A", 1000.0, 600, false),
            piece("B", 10_000.0, 3600, true),
        ],
        &[],
        &walk("A", None, 60.0, 1200),
    );
    assert_eq!(r.stuck, 0.0);
    assert_eq!(r.rewrite, 500.0);
    assert_eq!(r.weekly, BTreeMap::from([("B".to_string(), 1100.0)]));
    assert_eq!(
        r.left,
        vec![
            ("A".to_string(), 400.0, 600),
            ("B".to_string(), 8900.0, 3600)
        ]
    );
}

/// 缓存期内回到用过的号只补写新长的那段：本会话从 B 起，B 上有缓存到 10_000；换回 B 时按 `grow` 算（每分钟 6）。
#[test]
fn back_to_a_cached_account_only_rewrites_what_grew() {
    let mut w = walk("A", None, 60.0, 1200);
    w.grow = 6.0;
    w.cache = BTreeMap::from([("B".to_string(), 10_000)]);
    let r = rollout(
        &[
            piece("A", 1000.0, 600, false),
            piece("B", 10_000.0, 3600, false),
        ],
        &[],
        &w,
    );
    assert_eq!(r.rewrite, 60.0, "换回 B 那一刻是第 10 分钟：6 × 10");
}

/// 别的会话守在 C（周上限卡着）那份上用到用完：他用掉的记在 C 的周额度上，之后并进池子跟本会话抢 A。
#[test]
fn others_guard_their_piece_then_join_the_pool() {
    let pieces = [
        piece("A", 1200.0, 3600, false),
        piece("C", 600.0, 3600, true),
    ];
    let others = [Guard {
        acct: "C".into(),
        at: Some(1),
        rate: 30.0,
    }];
    let mut w = walk("A", None, 60.0, 1800);
    w.m = 2.0;
    let r = rollout(&pieces, &others, &w);
    assert_eq!(r.weekly, BTreeMap::from([("C".to_string(), 600.0)]));
    // 0–600 s：池子只有本会话（60/分）⇒ A 用掉 600；600 s 起他并进来（60/分）⇒ 120/分，余下 600 再用 5 分钟；之后 15 分钟全卡住。
    assert_eq!(r.stuck, 120.0 * 15.0);
    assert!(r.left.is_empty(), "{r:?}");
}

/// 形状不对 ⇒ 报错（策略这一判走兜底），不当 0：池子没有 `sessions` · 要推的那条会话不在池里。
#[test]
fn a_bad_argument_is_an_error() {
    let e = super::super::code::engine().expect("沙箱挂得上积木库");
    for src in [
        r#"lib::rollout(#{ now: 0, accounts: [] }, #{ caps: #{}, walks: [] })"#,
        r#"lib::rollout(#{ now: 0, accounts: [], sessions: [] }, #{ caps: #{}, sid: "x", walks: [] })"#,
    ] {
        let err = e.eval::<rhai::Dynamic>(src).expect_err("该报错");
        assert!(err.to_string().contains("lib::rollout"), "{err}");
    }
}

// ───────────── 照 ctx 搭份数：`lib::rollout(ctx, plan)` ─────────────

const DAY: i64 = 1_800_000_000 / 86_400 * 86_400;

fn chain(k: f64) -> Chain {
    Chain {
        k,
        cap: Caps {
            segs: Vec::new(),
            dflt: 100.0,
        },
        span: 18_000,
        clock: 0,
        up: false,
        week: None,
    }
}

/// ★ 反例 C：两号都空着、3 小时后起饱和需求 10 小时。此刻给 an 开窗（之后 10 小时里它供第 0–5 · 5–10 · 10–15 小时三份），
/// 不开就等用到才开（第 3 小时 50 分起，只供两份）⇒ 开窗那一走法卡住的少一整份（100 点 × 1% ≈ 1000）。
#[test]
fn warming_an_idle_window_now_buys_a_whole_piece_under_later_saturation() {
    let k = 1000.0;
    let chains = [chain(k), chain(k)];
    let pieces = [
        Piece::shut("an", 0, 0, false),
        Piece::shut("b", 0, 1, false),
    ];
    let mut steps = vec![0.0; 18];
    steps.extend(vec![2000.0; 60]);
    let mut w = walk("b", Some(1), 0.0, 13 * 3600);
    w.kfull = 0.0;
    w.steps = steps;
    let idle = run(&pieces, &chains, &[], &w);
    w.warm = vec![0];
    let warm = run(&pieces, &chains, &[], &w);
    assert!(
        idle.stuck - warm.stuck >= 100.0 * k - 1e-6,
        "开窗少卡 {} · 不开 {idle:?} · 开 {warm:?}",
        idle.stuck - warm.stuck
    );
}

/// ctx 里一个号（Rhai 原文）：两窗用量 · `resets` 两格 · 1% ≈ · 有没有周窗（没有 ⇒ 只有 5 小时那一窗）· 开窗取整往哪边。
fn one(
    id: &str,
    used: (f64, f64),
    resets: (&str, &str),
    tpp: (u64, &str),
    weekly: bool,
    up: &str,
) -> String {
    let week = if weekly {
        format!(
            r#", "7d": #{{ used: {}, resets: {}, tokensPerPct: {}, rate: (), span: 604800, open: false }}"#,
            used.1, resets.1, tpp.1
        )
    } else {
        String::new()
    };
    format!(
        r#"#{{ id: "{id}", kind: "sub", sendable: true, refusedUntil: (), windows: #{{
              "5h": #{{ used: {}, resets: {}, tokensPerPct: {}, rate: (), span: 18000, open: false, windowGrid: #{{ up: {up} }} }}{week} }} }}"#,
        used.0, resets.0, tpp.0
    )
}

/// 池里一条会话（Rhai 原文）：在用 `current`、用速 `pace`。
fn member(sid: &str, current: &str, pace: f64) -> String {
    format!(
        r#"#{{ sid: "{sid}", start: "{current}", current: "{current}", once: false, off: [], temp: [], tried: [],
              pace: {pace}, paceShort: (), inflight: (), bins: [], spread: (), context: (),
              writeExtra: (), ttl: (), grow: (), cached: #{{}} }}"#
    )
}

/// 拼一份整池 ＋ plan，调 `lib::rollout`，回第一种走法第一条路径那一份。
fn raw_pool(now: i64, accts: &[String], sessions: &[String], plan: &str) -> rhai::Map {
    let src = format!(
        r#"let pool = #{{ now: {now}, clock: {}, accounts: [{}], sessions: [{}] }};
           let parts = lib::rollout(pool, {plan});
           parts.runs[0][0]"#,
        (now % 86_400) / 60,
        accts.join(", "),
        sessions.join(", ")
    );
    super::super::code::engine()
        .expect("沙箱挂得上积木库")
        .eval(&src)
        .unwrap_or_else(|e| panic!("跑得通：{e}"))
}

/// 只有一条会话 `s` 的池子。
fn raw_of(now: i64, accts: &[String], current: &str, pace: f64, plan: &str) -> rhai::Map {
    raw_pool(now, accts, &[member("s", current, pace)], plan)
}

/// ★ 推演读整池：b 剩 10 点（1% ≈ 1000），本会话每分钟 100。池里另一条会话也在 b 上（每分钟 100）⇒ 50 分钟用完、余下 70 分钟两条都卡住
/// （14000）；固定分号把那一条放到 c 上 ⇒ 本会话独用 b，100 分钟用完、卡 20 分钟（2000）。
#[test]
fn the_rollout_loads_an_account_with_the_other_members_on_it() {
    let now = DAY + 10 * 3600;
    let b = one(
        "b",
        (90.0, 0.0),
        (&(now + 3 * 3600).to_string(), "()"),
        (1000, "()"),
        false,
        "()",
    );
    let mut c = one(
        "c",
        (0.0, 0.0),
        (&(now + 3 * 3600).to_string(), "()"),
        (1000, "()"),
        false,
        "()",
    );
    c = c.replace(r#"sendable: true"#, r#"sendable: false"#);
    let sessions = [member("s", "b", 100.0), member("t", "b", 100.0)];
    let shared = raw_pool(
        now,
        &[b.clone(), c.clone()],
        &sessions,
        r#"#{ caps: #{ b: #{ "5h": 100 } }, sid: "s", walks: ["b"], paths: 1, horizon: 7200 }"#,
    );
    assert_eq!(f(&shared, "stuck"), 200.0 * 70.0, "{shared:?}");
    let apart = raw_pool(
        now,
        &[b, c],
        &sessions,
        r#"#{ caps: #{ b: #{ "5h": 100 } }, sid: "s", assign: #{ t: "c" }, walks: ["b"], paths: 1, horizon: 7200 }"#,
    );
    assert_eq!(f(&apart, "stuck"), 100.0 * 20.0, "{apart:?}");
}

/// ★ 池外负载照每窗的 `away`（点 / 分）：b 剩 10 点、`away` 每分钟 1 点（1% ≈ 1000 ⇒ 每分钟 1000）⇒ 本会话守着那份连池外一起 9 分钟多用完，
/// 余下都算卡住；`away` 空 ⇒ 本会话独用 100 分钟。
#[test]
fn load_from_outside_the_pool_comes_from_each_windows_away() {
    let now = DAY + 10 * 3600;
    let b = |away: &str| {
        one(
            "b",
            (90.0, 0.0),
            (&(now + 3 * 3600).to_string(), "()"),
            (1000, "()"),
            false,
            "()",
        )
        .replace("windowGrid", &format!("away: {away}, windowGrid"))
    };
    let plan = r#"#{ caps: #{ b: #{ "5h": 100 } }, walks: ["b"], paths: 1, horizon: 7200 }"#;
    let alone = raw_of(now, &[b("()")], "b", 100.0, plan);
    assert_eq!(f(&alone, "stuck"), 100.0 * 20.0, "{alone:?}");
    let crowded = raw_of(now, &[b("1.0")], "b", 100.0, plan);
    assert!(f(&crowded, "stuck") > 100.0 * 100.0, "{crowded:?}");
}

fn f(m: &rhai::Map, k: &str) -> f64 {
    m.get(k).and_then(|v| v.as_float().ok()).unwrap_or(f64::NAN)
}

/// ★ 反例 D：周窗在固定时刻重置（facts 推到的那个 `resets.w7d`，此刻 10:00 ⇒ 22:00），不是此刻 ＋ 7 天：
/// b 周剩 10 点（1% ≈ 1000），本会话每分钟 100：100 分钟用完周额度、卡到 22:00，之后新的一周接着供。
#[test]
fn the_weekly_window_resets_at_its_fixed_time() {
    let now = DAY + 10 * 3600;
    let b = one(
        "b",
        (0.0, 90.0),
        ("()", &(now + 12 * 3600).to_string()),
        (1000, "1000"),
        true,
        "()",
    );
    let plan = format!(
        r#"#{{ caps: #{{ b: #{{ "5h": 100, "7d": 100 }} }}, walks: ["b"], paths: 1, horizon: {} }}"#,
        13 * 3600
    );
    let r = raw_of(now, &[b], "b", 100.0, &plan);
    assert_eq!(f(&r, "stuck"), 100.0 * (720.0 - 100.0), "{r:?}");
    let wk = r["weekly"].clone().cast::<rhai::Map>();
    assert_eq!(
        wk.get("b").and_then(|v| v.as_float().ok()),
        Some(10_000.0),
        "{r:?}"
    );
}

/// ★ 空着的 5 小时窗 12:07 头一次用 ⇒ 开窗取到 12:00、17:00 重置（取整往哪边说不出 ⇒ 往下，作废早算）；`windowGrid.up` ⇒ 12:10 · 17:10。
#[test]
fn a_window_first_used_at_12_07_resets_at_17_00() {
    let now = DAY + 12 * 3600 + 7 * 60;
    let plan =
        r#"#{ caps: #{ a: #{ "5h": 100, "7d": 100 } }, walks: ["a"], paths: 1, horizon: 3600 }"#;
    for (up, reset) in [("()", DAY + 17 * 3600), ("true", DAY + 17 * 3600 + 600)] {
        let a = one("a", (0.0, 0.0), ("()", "()"), (1000, "()"), false, up);
        let r = raw_of(now, &[a], "a", 100.0, plan);
        let left = r["left"].clone().cast::<rhai::Array>();
        let at: Vec<i64> = left
            .iter()
            .map(|x| x.clone().cast::<rhai::Array>()[2].as_int().unwrap_or(0))
            .collect();
        assert_eq!(at, vec![reset], "取整 {up}：{r:?}");
    }
}

/// ★ 只有 5 小时窗的号用掉的周额度恒为 0：周额度只跟着号自己证据上的周窗走，设置里给了 `7d` 上限也不编一个出来；
/// 同样的号带一格周窗（正控）⇒ 记得到周额度。
#[test]
fn an_account_with_only_a_five_hour_window_spends_no_weekly_quota() {
    let now = DAY + 10 * 3600;
    let plan =
        r#"#{ caps: #{ a: #{ "5h": 100, "7d": 100 } }, walks: ["a"], paths: 1, horizon: 7200 }"#;
    let weekly_of = |has_week: bool| {
        let resets7 = (now + 3 * 86_400).to_string();
        let a = one(
            "a",
            (40.0, 0.0),
            (&(now + 3600).to_string(), &resets7),
            (1000, "1000"),
            has_week,
            "()",
        );
        let r = raw_of(now, &[a], "a", 100.0, plan);
        r["weekly"]
            .clone()
            .cast::<rhai::Map>()
            .get("a")
            .and_then(|v| v.as_float().ok())
            .unwrap_or(0.0)
    };
    assert_eq!(weekly_of(false), 0.0, "只有 5 小时窗");
    assert!(weekly_of(true) > 0.0, "带周窗的正控");
}

/// ★ 周额度只算真有 7d 那一窗的号，不拿「第二短的那一窗」当周窗：只有 7d 的号用的全是周额度；5 小时 ＋ 30 天窗的号
/// 用掉的周额度为 0（30 天窗照样卡着它：30 天剩半点 ⇒ 500 token 之后卡住）。
#[test]
fn only_a_real_week_window_counts_as_weekly_quota() {
    let now = DAY + 10 * 3600;
    let week_only = format!(
        r#"#{{ id: "a", kind: "sub", sendable: true, refusedUntil: (), windows: #{{
              "7d": #{{ used: 40.0, resets: {}, tokensPerPct: 1000, rate: (), span: 604800, open: true }} }} }}"#,
        now + 3 * 86_400
    );
    let plan = r#"#{ caps: #{ a: #{ "5h": 100, "7d": 100, "30d": 100 } }, walks: ["a"], paths: 1, horizon: 600 }"#;
    let r = raw_of(now, &[week_only], "a", 100.0, plan);
    let wk = r["weekly"].clone().cast::<rhai::Map>();
    assert_eq!(
        wk.get("a").and_then(|v| v.as_float().ok()),
        Some(60.0 * 1000.0),
        "只有 7d 的号：守着的那一份（周剩 60 点）全记周额度 {r:?}"
    );
    let month = format!(
        r#"#{{ id: "a", kind: "sub", sendable: true, refusedUntil: (), windows: #{{
              "5h": #{{ used: 0.0, resets: {}, tokensPerPct: 1000, rate: (), span: 18000, open: true }},
              "30d": #{{ used: 99.5, resets: {}, tokensPerPct: 1000, rate: (), span: 2592000, open: true }} }} }}"#,
        now + 3600,
        now + 20 * 86_400
    );
    let r = raw_of(now, &[month], "a", 100.0, plan);
    let wk = r["weekly"].clone().cast::<rhai::Map>();
    assert!(wk.get("a").is_none(), "5h ＋ 30 天窗的号没有周额度 {r:?}");
    assert_eq!(
        f(&r, "stuck"),
        100.0 * 10.0 - 500.0,
        "30 天窗剩半点卡着 {r:?}"
    );
}

/// 号多 · 走法多时积木自己减路径（交回的原始量不撞沙箱的数组 / 表上限）：150 个号、6 种走法、要 32 条路径 ⇒ 少于 32 条、至少 1 条。
#[test]
fn many_accounts_cut_paths_not_the_sandbox_limits() {
    let now = DAY + 10 * 3600;
    let mut accts = Vec::new();
    let mut caps = Vec::new();
    for i in 0..150 {
        let id = format!("n{i:03}");
        accts.push(format!(
            r#"#{{ id: "{id}", kind: "sub", sendable: true, refusedUntil: (), windows: #{{
                  "5h": #{{ used: 50.0, resets: {}, tokensPerPct: 1000, rate: (), span: 18000, open: true, away: 0.1, windowGrid: #{{ up: () }} }} }} }}"#,
            now + 600 * (i + 1)
        ));
        caps.push(format!(r#"{id}: #{{ "5h": 100, "7d": 100 }}"#));
    }
    let src = format!(
        r#"let pool = #{{ now: {now}, clock: 600, accounts: [{}],
              sessions: [#{{ sid: "s", current: "n000", pace: 300.0, paceShort: (), inflight: (), bins: [], spread: (), context: 1000,
                          writeExtra: 1.9, ttl: 3600, grow: 1.0, cached: #{{}} }}] }};
           let parts = lib::rollout(pool, #{{ caps: #{{ {} }}, walks: ["n000", "n001", "n002", "n003", "hold", #{{ warm: "n004" }}], paths: 32 }});
           [parts.paths, parts.runs.len(), parts.runs[5].len()]"#,
        accts.join(", "),
        caps.join(", ")
    );
    let v: rhai::Array = super::super::code::engine()
        .expect("沙箱挂得上积木库")
        .eval(&src)
        .unwrap_or_else(|e| panic!("跑得通：{e}"));
    let n = v[0].as_int().unwrap_or(0);
    assert!((1..32).contains(&n), "路径 {n}");
    assert_eq!(v[1].as_int().ok(), Some(6));
    assert_eq!(v[2].as_int().ok(), Some(n));
}

/// ★ 换去别的会话也守着的号：一起守的那份用完，别的会话照它们的用速并进池子，不是从此不用了。同上一条的号与用速，本会话换去 C：
/// 0–300 s 两条一起守 C（120/分）把 600 用完；之后两条都在池子里（120/分）用 A 的 1200，10 分钟；余下 15 分钟全卡住 ⇒ 跟留着一样卡 1800。
/// 不并进池子 ⇒ 别的会话 300 s 后的用量不算，看着只卡 300，像是换过去少卡 1500。
#[test]
fn others_sharing_the_target_rejoin_the_pool_when_it_runs_out() {
    let pieces = [
        piece("A", 1200.0, 3600, false),
        piece("C", 600.0, 3600, true),
    ];
    let others = [Guard {
        acct: "C".into(),
        at: Some(1),
        rate: 30.0,
    }];
    let mut w = walk("C", Some(1), 60.0, 1800);
    w.m = 2.0;
    w.share = Some(60.0);
    w.kfull = 0.0;
    w.rejoin = true;
    assert_eq!(rollout(&pieces, &others, &w).stuck, 120.0 * 15.0);
    w.rejoin = false;
    assert_eq!(rollout(&pieces, &others, &w).stuck, 60.0 * 5.0);
}

/// ★ 一窗没读到过的号（`windows` 空）不补 5 小时窗、不估 1% ≈ 多少：进交回的说不清那一列（号 · `unread`），不进 `accts`，
/// 推演里没有它的份（本会话守着 b 用完就卡住，不会落到 u 上）；往它那儿走的那一种走法交 `()`。
#[test]
fn an_account_never_read_is_unclear_not_a_guessed_window() {
    let now = DAY + 10 * 3600;
    let b = one(
        "b",
        (90.0, 0.0),
        (&(now + 3 * 3600).to_string(), "()"),
        (1000, "()"),
        false,
        "()",
    );
    let u =
        r#"#{ id: "u", kind: "sub", sendable: true, refusedUntil: (), windows: #{} }"#.to_string();
    let src = format!(
        r#"let pool = #{{ now: {now}, clock: {}, accounts: [{b}, {u}], sessions: [{}] }};
           lib::rollout(pool, #{{ caps: #{{ b: #{{ "5h": 100 }}, u: #{{}} }}, walks: ["b", "u"], paths: 1, horizon: 7200 }})"#,
        (now % 86_400) / 60,
        member("s", "b", 100.0)
    );
    let out: rhai::Map = super::super::code::engine()
        .expect("沙箱挂得上积木库")
        .eval(&src)
        .unwrap_or_else(|e| panic!("跑得通：{e}"));
    let v: serde_json::Value = rhai::serde::from_dynamic(&rhai::Dynamic::from(out)).expect("交回");
    assert_eq!(v["unclear"], serde_json::json!([["u", "unread"]]), "{v}");
    assert!(v["accts"].get("u").is_none(), "{v}");
    let to_b = &v["runs"][0][0];
    assert_eq!(to_b["stuck"].as_f64(), Some(100.0 * 20.0), "{v}");
    assert!(
        to_b["left"]
            .as_array()
            .is_some_and(|l| l.iter().all(|x| x[0] != "u")),
        "{v}"
    );
    assert!(v["runs"][1].is_null(), "往说不清的号走不推：{v}");
}

/// ★ 周窗的 `resets` 早在此刻之前、窗长只有 1 秒、此刻 10¹²：下一次重置一步算到此刻之后（不逐窗往后挪），
/// 交回的周重置落在此刻之后一秒之内。逐窗循环的样子要挪 10¹² 次、等不回来。
#[test]
fn a_long_past_weekly_reset_jumps_to_the_next_one_in_one_step() {
    let now: i64 = 1_000_000_000_000;
    let b = one("b", (0.0, 10.0), ("()", "1"), (1000, "1000"), true, "()")
        .replace("span: 604800", "span: 1");
    let src = format!(
        r#"let pool = #{{ now: {now}, clock: 0, accounts: [{b}], sessions: [{}] }};
           lib::rollout(pool, #{{ caps: #{{ b: #{{ "5h": 100, "7d": 100 }} }}, walks: ["b"], paths: 1, horizon: 3600 }})"#,
        member("s", "b", 100.0)
    );
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let out: Result<rhai::Map, String> = super::super::code::engine()
            .expect("沙箱挂得上积木库")
            .eval(&src)
            .map_err(|e| e.to_string());
        let _ = tx.send(out);
    });
    let out = rx
        .recv_timeout(guard_core::wall::CEILING)
        .expect("交回了（不逐窗往后挪、没跑成死循环）")
        .unwrap_or_else(|e| panic!("跑得通：{e}"));
    let v: serde_json::Value = rhai::serde::from_dynamic(&rhai::Dynamic::from(out)).expect("交回");
    let at = v["accts"]["b"]["reset7"]
        .as_i64()
        .unwrap_or_else(|| panic!("周重置：{v}"));
    assert!(
        at > now && at <= now + 1,
        "下一次周重置在此刻之后一秒内：{at} · {v}"
    );
}
