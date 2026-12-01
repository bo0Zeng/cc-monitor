//! `rotation.json` 的形：策略副本按内容只存一份在顶层 `copies`，`plan` 与自己一份只写键 · 本机池跨判记的按家住 `pools` ·
//! 每会话一格 `pool`（不轮换 · 本机池 · 自己一份）· 读回来跟写出去的一样；各步升级（纯）。纯内存，不碰盘。

use super::*;
use serde_json::{json, Value};

/// 第六版原文接着升到这一版、读成 [`Book`]（升级步的判据看最终读成的那一份）。
fn to_now(v6: Value) -> Book {
    serde_json::from_value(v6_to_v7(v6).expect("升到第七版")).expect("读成这一版")
}

fn copy(id: &str, rev: &str) -> Copy {
    Copy {
        id: id.into(),
        rev: rev.into(),
        code: "\n\nfn decide(pool) { #{ plan: #{} } }\n".into(),
        settings: json!({"accounts": [{"id": "a"}]}),
        tz: None,
        time_varying: false,
        form: Value::Null,
    }
}

/// ★ 本机池那份只在顶层一份；本机池的 memo · 叫醒 · 上一判按家住；会话带 `pool` 三态：缺 ＝ 不轮换 · `"machine"` ·
/// `{own: {copy, note}}`（单人池的副本与它记的随那一条）；读回来跟写出去的一样。
#[test]
fn the_plan_and_the_pools_live_at_the_top_and_round_trip() {
    let mut b = Book::default();
    b.plan = Some(std::sync::Arc::new(copy("mine", "h:1")));
    b.saw("s1", "claude-code", "a", true, 100);
    b.saw("s2", "claude-code", "a", true, 100);
    b.saw("s3", "claude-code", "a", true, 100);
    b.sessions.get_mut("s2").expect("s2").pool = None;
    b.sessions.get_mut("s3").expect("s3").pool = Some(Join::Own(OwnPool {
        copy: copy("solo", "h:7"),
        note: PoolNote {
            memo: Some(json!({"n": 2})),
        },
    }));
    b.pools.insert(
        "claude-code".into(),
        PoolNote {
            memo: Some(json!({"late": "b"})),
        },
    );
    // s4 跟 s3 用同一份副本：顶层只存一份。
    b.saw("s4", "claude-code", "a", true, 100);
    b.sessions.get_mut("s4").expect("s4").pool = Some(Join::Own(OwnPool {
        copy: copy("solo", "h:7"),
        note: PoolNote::default(),
    }));
    let v: Value = serde_json::to_value(&b).expect("写");
    let plan_key = v["plan"].as_str().expect("plan 只写键");
    assert_eq!(v["copies"][plan_key]["id"], "mine", "{v:#}");
    assert_eq!(
        v["copies"].as_object().map(|o| o.len()),
        Some(2),
        "两份副本各一份：{v:#}"
    );
    assert_eq!(
        v.to_string().matches(r#""id":"solo""#).count(),
        1,
        "同一份副本只存一份：{v:#}"
    );
    assert_eq!(v["pools"]["claude-code"]["memo"]["late"], "b");
    assert_eq!(
        v["pools"]["claude-code"],
        json!({"memo": {"late": "b"}}),
        "池子只记 memo：{v:#}"
    );
    assert_eq!(v["sessions"]["s1"]["pool"], json!("machine"), "{v:#}");
    assert!(
        v["sessions"]["s2"].get("pool").is_none(),
        "不轮换 ⇒ 不写：{v:#}"
    );
    let solo = v["sessions"]["s3"]["pool"]["own"]["copy"]
        .as_str()
        .expect("自己一份只写键");
    assert_eq!(v["copies"][solo]["id"], "solo");
    assert_eq!(v["sessions"]["s4"]["pool"]["own"]["copy"], solo);
    assert_eq!(v["sessions"]["s3"]["pool"]["own"]["note"]["memo"]["n"], 2);
    assert!(v["sessions"]["s1"].get("rotate").is_none(), "{v:#}");
    for gone in ["forNew", "gen"] {
        assert!(v.get(gone).is_none(), "顶层还有 {gone}：{v:#}");
    }
    for gone in ["uses", "memo", "wake"] {
        assert!(
            v["sessions"]["s1"].get(gone).is_none(),
            "会话上还有 {gone}：{v:#}"
        );
    }
    let back: Book = serde_json::from_value(v).expect("读回");
    assert_eq!(back, b, "读回来跟写出去的一样");
}

/// 一份第四版的原文：`forNew` 是 mine；s1 · s2 各载入 mine 的一个版本（s2 后到在用的号）· s3 不轮换 · s4 载入别的一份 other；
/// s1 · s4 带会话 memo。
fn v4() -> Value {
    let c = |rev: &str| serde_json::to_value(copy("mine", rev)).expect("副本");
    json!({
        "sessions": {
            "s1": {"agent": "claude-code", "start": "a", "current": "b", "since": 100, "seen": 100, "uses": "mine@h:1",
                   "temp": ["b"], "memo": {"n": 1}, "wake": {"at": 500},
                   "log": [{"at": 150, "from": "a", "to": "b", "cause": {"k": "useNow"},
                            "saw": {"accounts": [{"id": "a", "used5h": 91.0, "resets5h": 900, "rate5h": 0.5, "others": 0.1}],
                                    "pace": 1200.0}}]},
            "s2": {"agent": "claude-code", "start": "a", "current": "a", "since": 200, "seen": 200, "uses": "mine@h:2"},
            "s3": {"agent": "claude-code", "start": "a", "current": "a", "since": 300, "seen": 300},
            "s4": {"agent": "claude-code", "start": "a", "current": "a", "since": 400, "seen": 400, "uses": "other@h:9",
                   "memo": {"n": 3}}
        },
        "copies": {"mine@h:1": c("h:1"), "mine@h:2": c("h:2"), "other@h:9": serde_json::to_value(copy("other", "h:9")).expect("副本")},
        "forNew": "mine"
    })
}

/// ★ 第四版 ⇒ 第五版：`plan` 取 `forNew` 那份最近载入的副本（后到在用的号那条会话载入的那一版）；`uses` 是 `forNew` 那一份 ⇒
/// 本机池，是别的一份 ⇒ 自己一份、副本照它载入的那一版（它记的从零起）；
/// `copies` · `forNew` · 会话上的 memo 与叫醒丢掉；临时动作 · 换号记录照留，记录上只带 5 小时窗的旧事实摘要丢掉（第五版的摘要每号每窗）。
#[test]
fn a_v4_book_steps_to_v5() {
    let b = to_now(v5_to_v6(v4_to_v5(v4()).expect("升级")).expect("升级"));
    let plan = b.plan.as_deref().expect("plan");
    assert_eq!((plan.id.as_str(), plan.rev.as_str()), ("mine", "h:2"));
    let pools: Vec<(&str, Option<&Join>)> = b
        .sessions
        .iter()
        .map(|(k, s)| (k.as_str(), s.pool.as_ref()))
        .collect();
    let own = Join::Own(OwnPool {
        copy: copy("other", "h:9"),
        note: PoolNote::default(),
    });
    assert_eq!(
        pools,
        [
            ("s1", Some(&Join::Machine)),
            ("s2", Some(&Join::Machine)),
            ("s3", None),
            ("s4", Some(&own))
        ]
    );
    let s1 = &b.sessions["s1"];
    assert_eq!(
        (s1.current.as_str(), s1.temp.clone(), s1.log.len()),
        ("b", vec!["b".to_string()], 1)
    );
    assert_eq!(s1.log[0].saw, None, "旧摘要丢掉");
    assert!(b.pools.is_empty(), "会话上的 memo 与叫醒丢掉");
}

/// ★ `forNew` 空 · 账本里没有那份的副本 ⇒ `plan` 空（这台不轮换）。
#[test]
fn a_v4_book_without_a_copy_of_for_new_steps_to_no_plan() {
    for for_new in ["", "gone"] {
        let mut raw = v4();
        raw["forNew"] = json!(for_new);
        let b = to_now(v5_to_v6(v4_to_v5(raw).expect("升级")).expect("升级"));
        assert!(b.plan.is_none(), "{for_new}");
        for sid in ["s1", "s2", "s4"] {
            assert!(
                matches!(b.sessions[sid].pool, Some(Join::Own(_))),
                "{for_new}：载入过副本的 {sid} 照它自己那份轮换"
            );
        }
        assert_eq!(b.sessions["s3"].pool, None);
    }
}

/// ★ 清旧会话的期限取声明表轮换底本那一行的保留格（按条龄）：7 天。
#[test]
fn drop_after_comes_from_the_declared_retention() {
    assert_eq!(
        relay_route_core::ROTATION_FILE.row.retain,
        relay_route_core::Retain::EntryAge {
            ms: DROP_AFTER * 1000
        }
    );
    assert_eq!(DROP_AFTER, 7 * 86_400);
}

/// ★ 账本只装近来的会话：换过号 · 拖过顺序 · 去掉过号的会话，超过 [`DROP_AFTER`] 没被看见也清（下一次记新会话时）；
/// 近来还被看见的（换过号的也算）照留。
#[test]
fn long_gone_sessions_go_even_after_they_switched() {
    let mut b = Book::default();
    let log = |at| Log {
        at,
        from: "a".into(),
        to: "b".into(),
        cause: Cause::Order,
        why: None,
        saw: None,
    };
    for n in 0..20 {
        let sid = format!("old{n}");
        b.saw(&sid, "claude-code", "a", true, 100);
        let s = b.sessions.get_mut(&sid).expect("记下了");
        match n % 3 {
            0 => s.push_log(log(150)),
            1 => s.temp = vec!["b".into()],
            _ => s.off = vec!["b".into()],
        }
    }
    let now = 100 + DROP_AFTER + 10;
    b.saw("recent", "claude-code", "a", true, now - 60);
    b.sessions
        .get_mut("recent")
        .expect("记下了")
        .push_log(log(now - 30));
    b.saw("new", "claude-code", "a", true, now);
    assert_eq!(
        b.sessions.keys().map(String::as_str).collect::<Vec<_>>(),
        ["new", "recent"]
    );
}

/// ★ 换号记录至多留 50 条：第 51 条把最早那条挤掉。
#[test]
fn the_log_keeps_the_latest_fifty() {
    let mut s = Session::fresh("claude-code", "a", 0);
    for at in 1..=51 {
        s.push_log(Log {
            at,
            from: "a".into(),
            to: "b".into(),
            cause: Cause::Order,
            why: None,
            saw: None,
        });
    }
    assert_eq!(s.log.len(), 50);
    assert_eq!(s.log.first().map(|l| l.at), Some(2));
    assert_eq!(s.log.last().map(|l| l.at), Some(51));
}

/// ★ 中转头一回看见一条会话：起会话那一刻钉了不轮换（`rotate` 假）⇒ 记成 `pool` 缺（不轮换），没钉 ⇒ 本机池；
/// 已有的那一条再被看见（连换了开会话的号）不改它进哪个池子。
#[test]
fn a_first_sighting_pinned_at_launch_is_kept_out_of_the_pool() {
    let mut b = Book::default();
    assert!(b.saw("pinned", "codex", "a", false, 100));
    assert!(b.saw("free", "codex", "a", true, 100));
    assert_eq!(b.sessions["pinned"].pool, None);
    assert_eq!(b.sessions["free"].pool, Some(Join::Machine));
    assert!(b.saw("pinned", "codex", "b", true, 200));
    assert!(b.saw("free", "codex", "b", false, 200));
    assert_eq!(b.sessions["pinned"].pool, None, "已有的那一条不改");
    assert_eq!(
        b.sessions["free"].pool,
        Some(Join::Machine),
        "已有的那一条不改"
    );
}

/// ★ 两份之间的改动：新会话 · 删会话 · 改一条 · 池子 memo · 换 `plan` 各列一条；前一份逐条 apply 完等于后一份；没变 ⇒ 空。
#[test]
fn changes_replay_onto_the_before_book_into_the_after_book() {
    let mut before = Book::default();
    before.plan = Some(std::sync::Arc::new(copy("mine", "h:1")));
    before.saw("keep", "claude-code", "a", true, 100);
    before.saw("edit", "claude-code", "a", true, 100);
    before.saw("gone", "claude-code", "a", true, 100);
    assert!(
        Book::changes(&before, &before.clone()).is_empty(),
        "没变 ⇒ 空"
    );
    let mut after = before.clone();
    after.sessions.remove("gone");
    after.saw("new", "claude-code", "b", true, 200);
    after.sessions.get_mut("edit").expect("edit").current = "b".into();
    after.pools.insert(
        "claude-code".into(),
        PoolNote {
            memo: Some(json!({"n": 1})),
        },
    );
    after.plan = Some(std::sync::Arc::new(copy("mine", "h:2")));
    let cs = Book::changes(&before, &after);
    assert_eq!(
        cs.len(),
        6,
        "gone · new · edit · pools · 新副本 · plan 各一条：{cs:?}"
    );
    let mut replay = before.clone();
    for c in cs.iter().cloned() {
        replay.apply(c);
    }
    assert_eq!(replay, after);
    // 改动照盘上那一形往返不变（追加日志里那一行就是它）。
    let back: Vec<Change> =
        serde_json::from_value(serde_json::to_value(&cs).expect("写")).expect("读回");
    assert_eq!(back, cs);
}

/// ★ 第五版 ⇒ 第六版：本机池与自己一份记的 `wake` · `last` 丢掉，别的原样；读得成第六版。
#[test]
fn a_v5_book_steps_to_v6() {
    let own = json!({"own": {"copy": serde_json::to_value(copy("solo", "h:7")).expect("副本"),
                             "note": {"memo": {"n": 2}, "wake": {"at": 900}, "last": 700}}});
    let v5 = json!({
        "pools": {"claude-code": {"memo": {"late": "b"}, "wake": {"at": 900, "when": []}, "last": 800},
                  "codex": {"wake": {"at": 5}}},
        "sessions": {
            "s1": {"agent": "claude-code", "start": "a", "current": "a", "since": 1, "seen": 1, "pool": "machine"},
            "s2": {"agent": "claude-code", "start": "a", "current": "a", "since": 1, "seen": 1, "pool": own}
        }
    });
    let v = v5_to_v6(v5).expect("升级");
    assert_eq!(
        v["pools"]["claude-code"],
        json!({"memo": {"late": "b"}}),
        "{v:#}"
    );
    assert_eq!(v["pools"]["codex"], json!({}), "{v:#}");
    assert_eq!(
        v["sessions"]["s2"]["pool"]["own"]["note"],
        json!({"memo": {"n": 2}}),
        "{v:#}"
    );
    assert_eq!(v["sessions"]["s1"]["pool"], json!("machine"));
    let b = to_now(v);
    assert_eq!(b.pools["claude-code"].memo, Some(json!({"late": "b"})));
}

/// ★ 第六版 ⇒ 第七版：`plan` 与各会话自己一份里的整份副本搬进顶层 `copies`（内容一样的只一份），原处换成键；`gen` 丢掉；别的原样。
#[test]
fn a_v6_book_steps_to_v7_with_copies_kept_once() {
    let solo = serde_json::to_value(copy("solo", "h:7")).expect("副本");
    let own = json!({"own": {"copy": solo, "note": {"memo": {"n": 2}}}});
    let v6 = json!({
        "plan": serde_json::to_value(copy("mine", "h:1")).expect("副本"),
        "pools": {"claude-code": {"memo": {"late": "b"}}},
        "sessions": {
            "s1": {"agent": "claude-code", "start": "a", "current": "a", "since": 1, "seen": 1, "pool": "machine"},
            "s2": {"agent": "claude-code", "start": "a", "current": "a", "since": 1, "seen": 1, "pool": own},
            "s3": {"agent": "claude-code", "start": "a", "current": "b", "since": 2, "seen": 2, "pool": own}
        },
        "gen": 4
    });
    let v = v6_to_v7(v6).expect("升级");
    assert!(v.get("gen").is_none(), "{v:#}");
    assert_eq!(v["copies"].as_object().map(|o| o.len()), Some(2), "{v:#}");
    let k2 = v["sessions"]["s2"]["pool"]["own"]["copy"]
        .as_str()
        .expect("键");
    assert_eq!(
        v["sessions"]["s3"]["pool"]["own"]["copy"], k2,
        "同一份同一个键"
    );
    assert_eq!(
        v["sessions"]["s2"]["pool"]["own"]["note"],
        json!({"memo": {"n": 2}})
    );
    let b: Book = serde_json::from_value(v).expect("读成第七版");
    assert_eq!(b.plan.as_deref(), Some(&copy("mine", "h:1")));
    assert_eq!(
        b.sessions["s3"].pool,
        Some(Join::Own(OwnPool {
            copy: copy("solo", "h:7"),
            note: PoolNote {
                memo: Some(json!({"n": 2}))
            },
        }))
    );
    assert_eq!(b.pools["claude-code"].memo, Some(json!({"late": "b"})));
}

/// ★ 底本里一个键在 `copies` 里找不到 ⇒ 读不懂（不当不轮换）。
#[test]
fn a_key_missing_from_copies_is_unreadable() {
    let v = json!({"sessions": {"s": {"agent": "claude-code", "start": "a", "current": "a", "since": 1, "seen": 1,
                                       "pool": {"own": {"copy": "0000000000000000"}}}}});
    assert!(serde_json::from_value::<Book>(v).is_err());
}

/// ★ 改动里副本只写键：改一条用着已有副本的会话 ⇒ 那一条不带副本；头一回用上的副本先添一条；只差看见时刻的几条并成一条 `seen`。
#[test]
fn changes_carry_copy_keys_and_fold_seen_only_into_one() {
    let mut before = Book::default();
    for sid in ["a", "b", "c"] {
        before.saw(sid, "claude-code", "x", true, 100);
        before.sessions.get_mut(sid).expect("在").pool = Some(Join::Own(OwnPool {
            copy: copy("solo", "h:7"),
            note: PoolNote::default(),
        }));
    }
    let mut after = before.clone();
    after.sessions.get_mut("a").expect("a").current = "y".into();
    after.sessions.get_mut("b").expect("b").seen = 900;
    after.sessions.get_mut("c").expect("c").seen = 901;
    let cs = Book::changes(&before, &after);
    let line = serde_json::to_string(&cs).expect("写");
    assert!(!line.contains("decide"), "已有的副本不再带代码：{line}");
    assert_eq!(
        cs.iter().filter(|c| matches!(c, Change::Seen(_))).count(),
        1,
        "{cs:?}"
    );
    assert_eq!(cs.len(), 2, "a 一条 · 看见时刻一条：{cs:?}");
    let mut replay = before.clone();
    cs.into_iter().for_each(|c| replay.apply(c));
    assert_eq!(replay, after);
    // 换成一份没人用过的副本 ⇒ 先添那份、再改那一条。
    let mut next = after.clone();
    next.sessions.get_mut("a").expect("a").pool = Some(Join::Own(OwnPool {
        copy: copy("other", "h:1"),
        note: PoolNote::default(),
    }));
    let cs = Book::changes(&after, &next);
    assert!(
        matches!(cs.first(), Some(Change::Copy(c)) if c.id == "other"),
        "{cs:?}"
    );
    // 日志行里那一格的线上名是 `copy`（变体名交给容器的 `rename_all`）。
    let line = serde_json::to_value(cs.first().expect("添副本那一条")).expect("JSON");
    assert_eq!(
        line.as_object()
            .map(|o| o.keys().cloned().collect::<Vec<_>>()),
        Some(vec!["copy".to_string()]),
        "{line}"
    );
    let mut replay = after.clone();
    cs.into_iter().for_each(|c| replay.apply(c));
    assert_eq!(replay, next);
}

/// 一个号在摘要里：一窗 `5h`，用了 `used`。
fn saw_acct(id: &str, used: f64) -> SawAcct {
    SawAcct {
        id: id.into(),
        windows: vec![SawWin {
            win: cmd_wire::accounts::rotation::WinFact {
                key: "5h".into(),
                span: 18_000,
                open: true,
                used,
                resets: None,
                rate: None,
                tokens_per_pct: None,
            },
            away: None,
        }],
    }
}

/// 一条换号记录，`saw` 照给的几个号（空 ⇒ 没记 `saw`）。
fn log_at(at: u64, saw: &[SawAcct]) -> Log {
    Log {
        at,
        from: "a".into(),
        to: "b".into(),
        cause: Cause::Order,
        why: None,
        saw: (!saw.is_empty()).then(|| Saw {
            accounts: saw.to_vec(),
            pace: Some(at as f64),
            spread: Some(0.5),
            context: Some(at * 10),
        }),
    }
}

fn ids(l: &Log) -> Vec<String> {
    l.saw
        .as_ref()
        .map(|s| s.accounts.iter().map(|a| a.id.clone()).collect())
        .unwrap_or_default()
}

/// ★ 读口取最近几条：上限缺 ⇒ 整份原样；给了 ⇒ 最近那几条、先后照旧；0 ⇒ 空；比条数多 ⇒ 整份。
#[test]
fn log_tail_keeps_the_latest_n_in_order() {
    let log: Vec<Log> = (1..=5)
        .map(|at| log_at(at, &[saw_acct("a", 1.0)]))
        .collect();
    assert_eq!(log_tail(&log, None, false), log);
    let two = log_tail(&log, Some(2), false);
    assert_eq!(two.iter().map(|l| l.at).collect::<Vec<_>>(), vec![4, 5]);
    assert_eq!(two, log[3..].to_vec());
    assert!(log_tail(&log, Some(0), false).is_empty());
    assert_eq!(log_tail(&log, Some(9), false), log);
}

/// ★ 只给变了的：头一条整份；往后只留跟前一条同号那一项不一样的号（前一条没有的号算变了）；
/// `pace` · `spread` · `context` 照留。
#[test]
fn log_tail_changed_keeps_only_the_accounts_that_moved() {
    let log = vec![
        log_at(1, &[saw_acct("a", 1.0), saw_acct("b", 2.0)]),
        log_at(2, &[saw_acct("a", 1.0), saw_acct("b", 3.0)]),
        log_at(
            3,
            &[saw_acct("a", 1.0), saw_acct("b", 3.0), saw_acct("c", 0.0)],
        ),
        log_at(
            4,
            &[saw_acct("a", 1.0), saw_acct("b", 3.0), saw_acct("c", 0.0)],
        ),
    ];
    let out = log_tail(&log, None, true);
    assert_eq!(out[0], log[0]);
    assert_eq!(ids(&out[1]), vec!["b"]);
    assert_eq!(out[1].saw.as_ref().unwrap().accounts[0], saw_acct("b", 3.0));
    assert_eq!(ids(&out[2]), vec!["c"]);
    assert!(out[3].saw.as_ref().unwrap().accounts.is_empty());
    for (o, l) in out.iter().zip(&log) {
        let (o, l) = (o.saw.as_ref().unwrap(), l.saw.as_ref().unwrap());
        assert_eq!((o.pace, o.spread, o.context), (l.pace, l.spread, l.context));
    }
}

/// ★ 省不得的给整份：前一条没有 `saw` ⇒ 这一条整份；前一条有的号这一条没了（省掉会读成「没变」）⇒ 整份；
/// 跟上限一起用 ⇒ 交出去的头一条整份（不跟没交出去的那条比）。
#[test]
fn log_tail_changed_gives_the_whole_snapshot_when_omitting_would_mislead() {
    let log = vec![
        log_at(1, &[saw_acct("a", 1.0), saw_acct("b", 2.0)]),
        log_at(2, &[]),
        log_at(3, &[saw_acct("a", 1.0), saw_acct("b", 2.0)]),
        log_at(4, &[saw_acct("a", 1.0)]),
        log_at(5, &[saw_acct("a", 1.0)]),
    ];
    let out = log_tail(&log, None, true);
    assert_eq!(out[1], log[1]);
    assert_eq!(out[2], log[2]);
    assert_eq!(out[3], log[3]);
    assert!(out[4].saw.as_ref().unwrap().accounts.is_empty());
    let tail = log_tail(&log, Some(1), true);
    assert_eq!(tail, vec![log[4].clone()]);
}

/// ★ 截过的那一段怎么说：上限缺 ⇒ 缺；`total` 是一共几条，到了 `LOG_KEPT` ⇒ 不是准数；`next` 是往更早续时交的
/// `limit`（上限加一页、至多 `total`；上限 0 当一条），已到最早那条 ⇒ 空。
#[test]
fn log_page_says_how_many_and_how_to_go_earlier() {
    use cmd_wire::accounts::rotation::RotLogPage;
    let of = |n: u64| -> Vec<Log> { (1..=n).map(|at| log_at(at, &[])).collect() };
    let page = |total, exact, next| Some(RotLogPage { total, exact, next });
    assert_eq!(log_page(&of(3), None), None);
    assert_eq!(log_page(&of(3), Some(5)), page(3, true, None));
    assert_eq!(log_page(&of(3), Some(3)), page(3, true, None));
    assert_eq!(log_page(&of(50), Some(20)), page(50, false, Some(40)));
    assert_eq!(log_page(&of(50), Some(40)), page(50, false, Some(50)));
    assert_eq!(log_page(&of(3), Some(0)), page(3, true, Some(1)));
    assert_eq!(log_page(&of(0), Some(2)), page(0, true, None));
    assert_eq!(LOG_KEPT, 50);
}
