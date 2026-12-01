//! 轮换的写（第五版）：改设置照声明校验、当场存成新版（只重写头，代码逐字节不变）· 冲突 · 这台用哪份 · 会话进哪个池子 ·
//! 策略文件加 / 复制 / 改名 / 删 · 设时区。临时家目录。

use super::*;
use crate::faces::accounts::rotation::rotation_view_face::strategies_with;
use crate::faces::accounts::rotation::rotation_view_face::tests::{Home, S1, S2};
use cmd_wire::accounts::rotation::{RotJoin, RotSeg, RotationStrategiesReq};
use serde_json::{json, Value};

fn code_of(src: &str) -> String {
    src.split_once("\n---*/")
        .map(|x| x.1.to_string())
        .unwrap_or_default()
}

/// 投到线上的那个码与 `data`（错误枚举 ⇒ 失败信封）。
fn wire_of<E: crate::wire::typed::Codes>(e: E) -> (String, Option<Value>) {
    let f = e.into_said();
    (
        cmd_wire::failed::Failed::code_or_fallback(f.code.clone()),
        f.data,
    )
}

fn file(home: &Home, id: &str) -> String {
    std::fs::read_to_string(home.root.join(format!("strategies/{id}.rhai"))).expect("那一份")
}

fn rev(home: &Home, id: &str) -> String {
    shelf::rev_of(&file(home, id))
}

fn mine() -> Value {
    json!({"caps": {"5h": [{"from": 0, "to": 1440, "v": 80}]}, "capKind": "soft",
           "accounts": [{"start": true}, {"id": "b", "delay": 30}]})
}

/// ★ 改设置交意图 ⇒ 照声明改完、当场存成那份的新版（只重写头、代码逐字节不变；没变 ⇒ 不写、版本照旧）；
/// 不合声明 ⇒ `refused` 带那一格、文件不动；行号越界 ⇒ `bad_args`；版本对不上 ⇒ `stale` 带此刻的版本。
#[test]
fn settings_edits_are_saved_into_the_file_as_a_new_version() {
    let home = Home::new("edit-save");
    let ctx = home.ctx();
    let before = file(&home, "by-list");
    let edit = |edit: RotEdit| {
        settings_with(
            &ctx,
            &home.own(),
            &RotationSettingsReq {
                strategy: "by-list".into(),
                edit,
                if_rev: rev(&home, "by-list"),
            },
        )
    };
    let settings = || {
        script::parse(&file(&home, "by-list"))
            .expect("读得懂")
            .head
            .settings
    };
    let got = edit(RotEdit::Add {
        account: "b".into(),
    })
    .expect("ok");
    assert_eq!(got.rev, rev(&home, "by-list"), "回的是写成以后的版本");
    edit(RotEdit::Set {
        key: "delay".into(),
        row: Some(1),
        v: json!(30),
    })
    .expect("ok");
    edit(RotEdit::Seg {
        key: "caps".into(),
        row: None,
        window: "5h".into(),
        at: None,
        seg: Some(RotSeg {
            from: "0:00".into(),
            to: "24:00".into(),
            v: 80.0,
        }),
    })
    .expect("ok");
    assert_eq!(settings(), mine(), "一步步改出来的就是那一份");
    assert_eq!(
        code_of(&file(&home, "by-list")),
        code_of(&before),
        "代码动了"
    );
    let saved = file(&home, "by-list");
    match edit(RotEdit::Set {
        key: "delay".into(),
        row: Some(1),
        v: json!(-1),
    }) {
        Err(RotationSettingsErr::Refused(_, r)) => assert_eq!(r.cells[0].cell, "accounts[1].delay"),
        other => panic!("该拒：{other:?}"),
    }
    assert!(matches!(
        edit(RotEdit::Remove { row: 9 }),
        Err(RotationSettingsErr::BadArgs(_))
    ));
    assert_eq!(file(&home, "by-list"), saved, "没收下的不动文件");
    let again = settings();
    assert_eq!(
        edit(RotEdit::Set {
            key: "delay".into(),
            row: Some(1),
            v: again["accounts"][1]["delay"].clone(),
        })
        .expect("ok")
        .rev,
        shelf::rev_of(&saved)
    );
    assert_eq!(file(&home, "by-list"), saved, "没变不写");
    match settings_with(
        &ctx,
        &home.own(),
        &RotationSettingsReq {
            strategy: "by-list".into(),
            edit: RotEdit::Move { from: 1, to: 0 },
            if_rev: "h:000000000000".into(),
        },
    ) {
        Err(e) => assert_eq!(
            wire_of(e),
            (
                "stale".to_string(),
                Some(json!({"rev": shelf::rev_of(&saved)}))
            )
        ),
        other => panic!("该撞上版本：{other:?}"),
    }
}

/// ★ 一格设过 ⇒ 恢复默认：头里那一行没有那个键了、看板那一格从默认来；清掉库里没有的号：号列表里只剩开会话的号与库里有的，代码逐字节不变。
#[test]
fn a_cell_goes_back_to_default_and_missing_accounts_are_cleared() {
    let home = Home::new("edit-reset");
    let ctx = home.ctx();
    home.settings_of(
        "by-list",
        json!({"accounts": [{"start": true}, {"id": "gone"}, {"id": "b", "delay": 30}]}),
    );
    let before = file(&home, "by-list");
    let edit = |edit: RotEdit| {
        settings_with(
            &ctx,
            &home.own(),
            &RotationSettingsReq {
                strategy: "by-list".into(),
                edit,
                if_rev: rev(&home, "by-list"),
            },
        )
        .expect("ok")
    };
    let accounts = || {
        script::parse(&file(&home, "by-list"))
            .expect("读得懂")
            .head
            .settings["accounts"]
            .clone()
    };
    edit(RotEdit::Reset {
        key: "delay".into(),
        row: Some(2),
    });
    assert_eq!(
        accounts(),
        json!([{"start": true}, {"id": "gone"}, {"id": "b"}])
    );
    let v = crate::faces::accounts::rotation::rotation_view_face::tests::strategy_view(
        &ctx, &home, "by-list",
    );
    let delay = v.board.rows[2]
        .cells
        .iter()
        .find(|c| c.key == "delay")
        .expect("delay");
    assert_eq!(delay.from, form::RotFrom::Default);
    edit(RotEdit::Prune {});
    assert_eq!(accounts(), json!([{"start": true}, {"id": "b"}]));
    assert_eq!(
        code_of(&file(&home, "by-list")),
        code_of(&before),
        "代码动了"
    );
}

/// ★ `rotation-plan`：这台载入一份此刻的版本（换了一份 ⇒ memo 清掉）；文件改了、不再设 ⇒ 照旧那一版；同一份再设 ⇒ 换成新版本；
/// `null` ⇒ 这台不轮换；那一份不在 · 读不懂 ⇒ `no_strategy`、原来那份照留。
#[test]
fn the_plan_is_what_this_machine_loads() {
    let home = Home::new("plan");
    let ctx = home.ctx();
    backend_accounts::rotation::face_change(&ctx.hop.store, &home.own(), |b| {
        b.pools.entry("claude-code".into()).or_default().memo = Some(json!({"n": 1}));
    })
    .expect("w");
    let set = |id: Option<&str>| {
        plan_with(
            &ctx,
            &home.own(),
            &RotationPlanReq {
                strategy: id.map(str::to_string),
            },
        )
    };
    let loaded = || {
        ctx.hop
            .store
            .now()
            .plan
            .as_deref()
            .map(|c| (c.id.clone(), c.rev.clone()))
    };
    set(Some("third")).expect("载入");
    let first = rev(&home, "third");
    assert_eq!(loaded(), Some(("third".to_string(), first.clone())));
    assert!(
        ctx.hop.store.now().pools.values().all(|p| p.memo.is_none()),
        "换了一份：上一份记的 memo 该清"
    );
    home.settings_of("third", json!({"accounts": [{"start": true}, {"id": "b"}]}));
    let second = rev(&home, "third");
    assert_ne!(first, second);
    assert_eq!(
        loaded(),
        Some(("third".to_string(), first)),
        "不再设 ⇒ 照旧那一版"
    );
    set(Some("third")).expect("载入新版");
    assert_eq!(loaded(), Some(("third".to_string(), second.clone())));
    shelf::write_file(&home.own(), "broken", "fn decide(").expect("写");
    for bad in ["broken", "nope"] {
        assert!(
            matches!(set(Some(bad)), Err(RotationPlanErr::NoStrategy(_))),
            "{bad}"
        );
        assert_eq!(
            loaded(),
            Some(("third".to_string(), second.clone())),
            "{bad}：照留"
        );
    }
    set(None).expect("不轮换");
    assert_eq!(loaded(), None);
}

/// ★ `rotation-join {sid, pool}`：只改那一条的 `pool`（不轮换 · 本机池 · 自己一份），别的会话一格不动；自己一份载入那份此刻的版本，
/// 那一份没有 ⇒ `no_strategy`；账本里没有的会话 ⇒ `no_session`。
#[test]
fn join_sets_only_that_sessions_pool() {
    use backend_accounts::rotation::rules::book::Join;
    let home = Home::new("join");
    let ctx = home.ctx();
    home.saw(&ctx, S1);
    home.saw(&ctx, S2);
    let join = |sid: &str, pool: Option<RotJoin>| {
        join_with(
            &ctx,
            &home.own(),
            &RotationJoinReq {
                sid: sid.into(),
                pool,
            },
        )
    };
    let pool = || ctx.hop.store.now().sessions[S1].pool.clone();
    let before = ctx.hop.store.now().sessions[S2].clone();
    join(S1, None).expect("不轮换");
    assert_eq!(pool(), None);
    assert_eq!(ctx.hop.store.now().sessions[S2], before, "别的会话一格不动");
    join(S1, Some(RotJoin::Own("by-reset".into()))).expect("自己一份");
    match pool() {
        Some(Join::Own(o)) => assert_eq!(
            (o.copy.id.as_str(), o.copy.rev.clone()),
            ("by-reset", rev(&home, "by-reset"))
        ),
        other => panic!("该是自己一份：{other:?}"),
    }
    assert!(matches!(
        join(S1, Some(RotJoin::Own("nope".into()))),
        Err(RotationJoinErr::NoStrategy(_))
    ));
    join(S1, Some(RotJoin::Machine)).expect("本机池");
    assert_eq!(pool(), Some(Join::Machine));
    assert!(matches!(
        join("99999999-9999-4999-8999-999999999999", None),
        Err(RotationJoinErr::NoSession(_))
    ));
}

/// ★ 单人池在用的那份（会话活着）删不得，与那一行的 `remove.enabled` 同一判。
#[test]
fn a_strategy_an_own_pool_runs_cannot_be_deleted() {
    let home = Home::new("own-del");
    let ctx = home.ctx();
    home.saw(&ctx, S1);
    join_with(
        &ctx,
        &home.own(),
        &RotationJoinReq {
            sid: S1.into(),
            pool: Some(RotJoin::Own("by-reset".into())),
        },
    )
    .expect("自己一份");
    let row = strategies_with(&ctx, &RotationStrategiesReq {}, &home.alive())
        .strategies
        .into_iter()
        .find(|s| s.id == "by-reset")
        .expect("那一行");
    assert!(!row.remove.enabled, "{row:?}");
    assert!(delete_with(
        &ctx,
        &home.own(),
        &RotationStrategyDeleteReq {
            id: "by-reset".into()
        },
        &home.alive(),
    )
    .is_err());
}

/// ★ 新建（不带原文）⇒ 照编辑器那一份存成一份：号列表 ＝ 账号库里的订阅号（按量号没有额度窗口，轮换不自己碰它），
/// 认得是编辑器存出来的；不是手写。
#[test]
fn a_new_strategy_is_the_editor_one_with_every_subscription_account() {
    let home = Home::new("new");
    let ctx = home.ctx();
    let got = add_with(
        &ctx,
        &home.own(),
        &RotationStrategyAddReq {
            source: None,
            name: "夜里".into(),
        },
    )
    .expect("新建");
    let f = script::parse(&file(&home, &got.id)).expect("读得懂");
    assert!(setup::editor::made_by(&f));
    let ids: Vec<Value> = ctx
        .hop
        .book()
        .accounts
        .iter()
        .filter(|a| !a.is_api_key())
        .filter_map(acct_core::ManifestAccount::route_id)
        .map(|id| json!({"id": id}))
        .collect();
    assert!(!ids.is_empty(), "夹具里有账号库");
    assert!(
        ctx.hop.book().accounts.iter().any(|a| a.is_api_key()),
        "夹具里有按量号"
    );
    assert_eq!(f.head.settings["accounts"], Value::Array(ids));
    let list = crate::faces::accounts::rotation::rotation_view_face::strategies_with(
        &ctx,
        &Default::default(),
        &|_| false,
    );
    let hand = |id: &str| list.strategies.iter().find(|x| x.id == id).map(|x| x.hand);
    assert_eq!((hand("夜里"), hand("by-list")), (Some(false), Some(true)));
}

/// ★ 策略文件：加（读不懂 ⇒ `bad_strategy` 带行；文件名就是给的名字）· 复制（另起一个文件名，内容一字不改）·
/// 改名（换文件名，指它的会话与「新会话用」跟着改；版本对不上 ⇒ `stale`；名字占了或写法不对 ⇒ `bad_args`）·
/// 删（活会话在用 · 新会话用的 ⇒ `in_use`）。
#[test]
fn strategy_files_are_added_copied_renamed_and_deleted() {
    let home = Home::new("files");
    let ctx = home.ctx();
    let src = file(&home, "by-reset");
    match add_with(
        &ctx,
        &home.own(),
        &RotationStrategyAddReq {
            source: Some("fn decide(ctx) {}".into()),
            name: "坏的".into(),
        },
    ) {
        Err(RotationStrategyAddErr::BadStrategy(_, b)) => assert_eq!(b.line, Some(1)),
        other => panic!("该拒：{other:?}"),
    }
    let added = add_with(
        &ctx,
        &home.own(),
        &RotationStrategyAddReq {
            source: Some(src.clone()),
            name: " 我的 ".into(),
        },
    )
    .expect("加");
    assert_eq!(added.id, "我的");
    assert_eq!(file(&home, &added.id), src);
    for bad in ["我的", "a/b", "..", "", "CON"] {
        assert!(
            matches!(
                add_with(
                    &ctx,
                    &home.own(),
                    &RotationStrategyAddReq {
                        source: Some(src.clone()),
                        name: bad.into()
                    }
                ),
                Err(RotationStrategyAddErr::BadArgs(_))
            ),
            "{bad:?}"
        );
    }
    let copied = copy_with(
        &ctx,
        &home.own(),
        &RotationStrategyCopyReq {
            id: added.id.clone(),
            name: "我的 2".into(),
        },
    )
    .expect("复制");
    assert_eq!(
        (copied.id.as_str(), file(&home, &copied.id)),
        ("我的 2", src.clone())
    );
    assert_eq!(
        rename_with(
            &ctx,
            &home.own(),
            &RotationStrategyRenameReq {
                id: copied.id.clone(),
                name: "改了".into(),
                if_rev: "h:x".into()
            }
        )
        .map_err(|e| wire_of(e).0)
        .err()
        .as_deref(),
        Some("stale")
    );
    home.saw(&ctx, S1);
    home.load(&ctx, S1, Some(&copied.id));
    ctx.setup.adopt(&home.own(), Some(&copied.id)).expect("w");
    assert!(
        matches!(
            rename_with(
                &ctx,
                &home.own(),
                &RotationStrategyRenameReq {
                    id: copied.id.clone(),
                    name: "我的".into(),
                    if_rev: rev(&home, &copied.id),
                }
            ),
            Err(RotationStrategyRenameErr::BadArgs(_))
        ),
        "名字占了"
    );
    let renamed = rename_with(
        &ctx,
        &home.own(),
        &RotationStrategyRenameReq {
            id: copied.id.clone(),
            name: "改了".into(),
            if_rev: rev(&home, &copied.id),
        },
    )
    .expect("改名");
    assert_eq!(renamed.id, "改了");
    assert_eq!(file(&home, "改了"), src, "内容一字不改");
    assert!(
        !home
            .root
            .join(format!("strategies/{}.rhai", copied.id))
            .exists(),
        "旧文件名没了"
    );
    assert_eq!(
        (
            crate::faces::accounts::rotation::rotation_view_face::tests::used(&ctx, S1).as_deref(),
            ctx.setup.plan_id().as_str()
        ),
        (Some("改了"), "改了"),
        "载入它的副本与「新会话用」跟着改"
    );
    let copied = renamed;
    let del = |id: &str| {
        delete_with(
            &ctx,
            &home.own(),
            &RotationStrategyDeleteReq { id: id.into() },
            &home.alive(),
        )
    };
    match del(&copied.id) {
        Err(RotationStrategyDeleteErr::InUse(_, u)) => assert_eq!(u.sids, [S1]),
        other => panic!("该拒：{other:?}"),
    }
    assert!(matches!(del("by-list"), Ok(_)), "这台没载入的那份删得掉");
    del(&added.id).expect("删");
    assert!(!home
        .root
        .join(format!("strategies/{}.rhai", added.id))
        .exists());
}

/// ★ 设时区：只把设置块里的 `tz` 换掉（说明 · 代码逐字节不变、设置照旧）；之后不再提示「时区不明」；
/// 版本对不上 ⇒ `stale`；不是 IANA 名 ⇒ `bad_args`。
#[test]
fn setting_the_zone_rewrites_only_tz() {
    let home = Home::new("edit-tz");
    let ctx = home.ctx();
    let before = file(&home, "by-list");
    let head_before = script::parse(&before).expect("读得懂").head;
    let req = |tz: &str, if_rev: String| RotationStrategyTzReq {
        id: "by-list".into(),
        tz: tz.into(),
        if_rev,
    };
    assert_eq!(
        tz_with(
            &ctx,
            &home.own(),
            &req("Asia/Shanghai", "h:000000000000".into())
        )
        .map_err(|e| wire_of(e).0)
        .err()
        .as_deref(),
        Some("stale")
    );
    assert!(matches!(
        tz_with(
            &ctx,
            &home.own(),
            &req("Mars/Olympus", rev(&home, "by-list"))
        ),
        Err(RotationStrategyTzErr::BadArgs(_))
    ));
    assert_eq!(file(&home, "by-list"), before, "拒了还动了文件");
    let got = tz_with(
        &ctx,
        &home.own(),
        &req("Asia/Shanghai", rev(&home, "by-list")),
    )
    .expect("设上");
    let after = file(&home, "by-list");
    assert_eq!(got.rev, shelf::rev_of(&after));
    assert_eq!(code_of(&after), code_of(&before), "代码动了");
    assert_eq!(
        after.split_once("/*--- rotation").map(|x| x.0),
        before.split_once("/*--- rotation").map(|x| x.0),
        "说明动了"
    );
    let head = script::parse(&after).expect("读得懂").head;
    assert_eq!(head.tz.as_deref(), Some("Asia/Shanghai"));
    assert!(!head.tz_unknown);
    assert_eq!(head.settings, head_before.settings);
    assert_eq!(head.form, head_before.form);
    let item = crate::faces::accounts::rotation::rotation_view_face::strategies_with(
        &ctx,
        &Default::default(),
        &home.alive(),
    )
    .strategies
    .into_iter()
    .find(|s| s.id == "by-list")
    .expect("那一份");
    assert!(!item.tz_unknown, "设了还说时区不明");
}

/// 一份旧的 ctx 写法的策略：头照编辑器那一份、设置值改过 · 带时区，代码用 `a.used.w5h` 那种旧写法。
fn old_ctx_source(settings: Value) -> String {
    let mut head = script::parse(&setup::editor::fresh(&[], None))
        .expect("编辑器那一份读得懂")
        .head;
    head.settings = settings;
    head.tz = Some("Asia/Shanghai".into());
    let json = serde_json::to_string_pretty(&head).expect("头");
    format!(
        "// 旧的说明\n\n/*--- rotation\n{json}\n---*/\nfn decide(ctx) {{\n  let u = ctx.accounts[0].used.w5h;\n  #{{ order: [] }}\n}}\n"
    )
}

/// 设置页那一形里「策略出错」那一条带不带［照编辑器重写］那颗按钮（后端给齐的那张表里有没有它）。
fn rewrite_flag(ctx: &Ctx, home: &Home, id: &str) -> Option<bool> {
    use cmd_wire::accounts::rotation::{RotHint, RotHintDo};
    crate::faces::accounts::rotation::rotation_view_face::tests::strategy_view(ctx, home, id)
        .hints
        .into_iter()
        .find(|n| matches!(n.hint, RotHint::StrategyError { .. }))
        .map(|n| {
            let rewrite = n.acts.iter().find(|a| a.does == RotHintDo::Rewrite);
            if let Some(a) = rewrite {
                assert_eq!(a.label, copy_text("rot.hint.rewrite", &[]));
                assert_eq!(
                    a.tip.as_deref(),
                    Some(copy_text("rot.hint.rewriteTip", &[]).as_str())
                );
            }
            rewrite.is_some()
        })
}

/// ★ 照编辑器重写：旧的 ctx 写法那一份 ⇒ 设置页出错那一条带 `rewrite`（别的出错不带）；重写后说明 · 代码换成编辑器的、
/// 头里的设置值 · 时区一格不动，读得懂、不再出错；回的版本就是盘上那一份的。版本对不上 ⇒ `stale`；没有那一份 ⇒ `no_strategy`；
/// 设置对不上编辑器的格 ⇒ `unfit`；拒了文件一字不动。
#[test]
fn rewriting_an_old_ctx_strategy_keeps_its_settings() {
    let home = Home::new("edit-rewrite");
    let ctx = home.ctx();
    let settings = json!({
        "accounts": [{"start": true}, {"id": "b", "caps": {"5h": [{"from": 0, "to": 1440, "v": 0}]}}],
        "smart": false
    });
    let old = old_ctx_source(settings.clone());
    shelf::write_file(&home.own(), "old", &old).expect("写旧的那一份");
    shelf::write_file(
        &home.own(),
        "div",
        "// 说明\n/*--- rotation\n{\"format\": 5, \"settings\": {\"accounts\": [{\"start\": true}]}}\n---*/\nfn decide(ctx) {\n  let x = 1 / 0;\n  #{ order: [] }\n}\n",
    )
    .expect("写会出错的那一份");
    assert_eq!(
        rewrite_flag(&ctx, &home, "old"),
        Some(true),
        "旧写法 ⇒ 重写得了"
    );
    assert_eq!(
        rewrite_flag(&ctx, &home, "div"),
        Some(false),
        "别的出错 ⇒ 不出重写"
    );

    let req = |id: &str, if_rev: String| RotationStrategyRewriteReq {
        id: id.into(),
        if_rev,
    };
    assert_eq!(
        rewrite_with(&ctx, &home.own(), &req("old", "h:000000000000".into()))
            .map_err(|e| wire_of(e).0)
            .err()
            .as_deref(),
        Some("stale")
    );
    assert_eq!(
        rewrite_with(&ctx, &home.own(), &req("nope", "h:000000000000".into()))
            .map_err(|e| wire_of(e).0)
            .err()
            .as_deref(),
        Some("no_strategy")
    );
    assert_eq!(file(&home, "old"), old, "拒了还动了文件");

    let unfit = old_ctx_source(json!({"accounts": "不是表"}));
    shelf::write_file(&home.own(), "unfit", &unfit).expect("写");
    assert_eq!(
        rewrite_with(&ctx, &home.own(), &req("unfit", rev(&home, "unfit")))
            .map_err(|e| wire_of(e).0)
            .err()
            .as_deref(),
        Some("unfit")
    );
    assert_eq!(file(&home, "unfit"), unfit, "拒了还动了文件");

    let got = rewrite_with(&ctx, &home.own(), &req("old", rev(&home, "old"))).expect("重写得了");
    let after = file(&home, "old");
    assert_eq!(got.rev, shelf::rev_of(&after));
    let f = script::parse(&after).expect("重写后读得懂");
    assert!(setup::editor::made_by(&f), "认得是编辑器那一份");
    assert_eq!(f.head.settings, settings, "设置值原样留");
    assert_eq!(f.head.tz.as_deref(), Some("Asia/Shanghai"), "时区原样留");
    assert_eq!(rewrite_flag(&ctx, &home, "old"), None, "重写后不再出错");
}

/// 照编辑器重写拒的那一句：「<哪一格>与编辑器不符：<为什么> · 需手动改」。
fn unfit_line(at: &str, why: &str) -> String {
    let why = match why {
        "unknown" => copy_text("beRotation.unfitWhy.unknown", &[]),
        "type" => copy_text("beRotation.why.type", &[]),
        "range" => copy_text("beRotation.unfitWhy.range", &[]),
        "of" => copy_text("beRotation.unfitWhy.of", &[]),
        "dup" => copy_text("beRotation.unfitWhy.dup", &[]),
        "account" => copy_text("beRotation.unfitWhy.account", &[]),
        "overlap" => copy_text("beRotation.unfitWhy.overlap", &[]),
        other => panic!("没登记的原因 {other}"),
    };
    copy_text("beRotation.unfit.at", &[("at", at), ("why", &why)])
}

/// 号那一行的一格（号名 · 格名）。
fn unfit_in(who: &str, cell: &str) -> String {
    copy_text("beRotation.unfit.in", &[("name", who), ("cell", cell)])
}

/// ★ 照编辑器重写对不上声明 ⇒ `unfit`，那一句写出哪一格、为什么：号那一行多一格编辑器没有的 `turns` ⇒ 号名 ＋ 键名 ＋「编辑器没有这一格」；
/// 文件不动。头读不懂 ⇒ 照旧那一句。
#[test]
fn an_unfit_rewrite_says_which_cell_and_why() {
    use crate::wire::typed::Codes as _;
    let home = Home::new("edit-rewrite-unfit");
    let ctx = home.ctx();
    let req = |id: &str| RotationStrategyRewriteReq {
        id: id.into(),
        if_rev: rev(&home, id),
    };
    let src = old_ctx_source(json!({"accounts": [{"start": true}, {"id": "lab", "turns": 2}]}));
    shelf::write_file(&home.own(), "turns", &src).expect("写");
    let f = rewrite_with(&ctx, &home.own(), &req("turns"))
        .expect_err("编辑器没有 turns ⇒ 拒")
        .into_said();
    assert_eq!(
        cmd_wire::failed::Failed::code_or_fallback(f.code.clone()),
        "unfit"
    );
    assert_eq!(f.said, unfit_line(&unfit_in("lab", "turns"), "unknown"));
    assert!(
        f.said.contains("lab") && f.said.contains("turns"),
        "{}",
        f.said
    );
    assert_eq!(file(&home, "turns"), src, "拒了还动了文件");

    shelf::write_file(&home.own(), "nohead", "fn decide(ctx) { #{ order: [] } }\n").expect("写");
    let f = rewrite_with(&ctx, &home.own(), &req("nohead"))
        .expect_err("没有头 ⇒ 拒")
        .into_said();
    assert_eq!(
        cmd_wire::failed::Failed::code_or_fallback(f.code.clone()),
        "unfit"
    );
    assert_eq!(f.said, copy_text("beRotation.edit.rewriteUnfit", &[]));
}

/// ★ 拒的那一句照 `form::Bad` 写（表驱动）：号那一行的一格写号名与格名（编辑器声明里有 ⇒ 它的标签，没有 ⇒ 键名；
/// 开会话的号那一行号名写「开会话的号」）· 号那一行本身写「号列表第 N 行」· 号列表 · 总体那一格 · 整个设置；每种原因各一句。
#[test]
fn the_unfit_line_names_the_cell_and_the_reason_for_each_kind() {
    use form::Bad;
    let settings =
        json!({"accounts": [{"start": true}, {"id": "lab"}, {"id": "lab"}], "smart": "是"});
    let start = copy_text("beRotation.unfit.start", &[]);
    let cases: Vec<(&str, &str, String)> = vec![
        ("accounts[1].turns", "unknown", unfit_in("lab", "turns")),
        (
            "accounts[0].caps.5h[0]",
            "range",
            unfit_in(&start, "用量上限"),
        ),
        ("accounts[1].in", "of", unfit_in("lab", "切入")),
        (
            "accounts[1].caps.5h[1]",
            "overlap",
            unfit_in("lab", "用量上限"),
        ),
        ("accounts[1].wait", "type", unfit_in("lab", "延迟")),
        (
            "accounts[2]",
            "dup",
            copy_text("beRotation.unfit.row", &[("n", "3")]),
        ),
        (
            "accounts[1]",
            "account",
            copy_text("beRotation.unfit.row", &[("n", "2")]),
        ),
        ("accounts", "type", copy_text("beRotation.unfit.list", &[])),
        (
            "smart",
            "type",
            copy_text("beRotation.unfit.top", &[("cell", "智能切换")]),
        ),
        (
            "turns",
            "unknown",
            copy_text("beRotation.unfit.top", &[("cell", "turns")]),
        ),
        ("", "type", copy_text("beRotation.unfit.all", &[])),
    ];
    for (cell, code, at) in cases {
        let bad = Bad {
            cell: cell.into(),
            code,
        };
        assert_eq!(
            unfit_said(&bad, &settings),
            unfit_line(&at, code),
            "{cell} · {code}"
        );
    }
}
