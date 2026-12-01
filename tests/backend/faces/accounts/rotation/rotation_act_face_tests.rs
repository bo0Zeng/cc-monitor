//! 会话侧的临时动作（基础功能层）：拖出来的先后 · 先不用的号 · 现在用。临时家目录（同 `rotation_view_face` 的判据家）。

use super::*;
use crate::faces::accounts::rotation::rotation_view_face::tests::{now, seen, Home, S1};

fn temp(ctx: &Ctx, home: &Home, op: RotTempOp) -> Result<RotationTempReply, RotationTempErr> {
    temp_with(
        ctx,
        &home.own(),
        &RotationTempReq { sid: S1.into(), op },
        now(),
        &crate::common::time::Tz::default(),
    )
}

/// ★ 临时动作只剩顺序里那三样（挪一行 · 先不用 · 清掉）：时间轴那一拖（`place`）入参解析就拒；清掉 ⇒ 空。
#[test]
fn only_the_order_ops_are_left() {
    let req = |op: serde_json::Value| {
        serde_json::from_value::<RotationTempReq>(serde_json::json!({ "sid": S1, "op": op }))
    };
    assert!(
        req(serde_json::json!({"place": {"account": "b", "t": now() + 60}})).is_err(),
        "时间轴那一拖随时间轴删"
    );
    for op in [
        serde_json::json!({"move": {"account": "b", "to": 1}}),
        serde_json::json!({"off": {"account": "b", "off": true}}),
        serde_json::json!("clear"),
    ] {
        assert!(req(op.clone()).is_ok(), "{op}");
    }
    let home = Home::new("temp");
    let ctx = home.ctx();
    home.saw(&ctx, S1);
    let cleared = temp(&ctx, &home, RotTempOp::Clear).expect("ok");
    assert!(cleared.temp.is_empty());
}

/// ★ 顺序里拖一行（第几格由后端照这个会话的顺序认）：松在第一格 ⇒ 现在用它；别处 ⇒ 「接下来先用谁」换成拖完那一串
/// （第二格起到挪动那一截的尽头）；没挪 ⇒ 不动；不在这台账号里 ⇒ `not_listed`。
#[test]
fn a_row_dragged_in_the_order_is_moved_there() {
    let home = Home::new("temp-move");
    let ctx = home.ctx();
    home.saw(&ctx, S1);
    let mv = |account: &str, to: usize| {
        temp(
            &ctx,
            &home,
            RotTempOp::Move {
                account: account.into(),
                to,
            },
        )
    };
    let ids = || -> Vec<String> {
        crate::faces::accounts::rotation::rotation_view_face::tests::session_view(&ctx, &home, S1)
            .lineup
            .into_iter()
            .map(|l| l.account)
            .collect()
    };
    let line = ids();
    assert!(line.len() >= 3, "{line:?}");
    let x = line[2].clone();
    let moved = mv(&x, 1).expect("ok").temp;
    assert_eq!(moved, [x.clone(), line[1].clone()], "{line:?}");
    assert!(
        crate::faces::accounts::rotation::rotation_view_face::tests::session_view(&ctx, &home, S1)
            .manual,
        "拖过 ⇒ 回包说手动排过"
    );
    let line = ids();
    let i = line.iter().position(|a| *a == x).expect("在");
    assert_eq!(mv(&x, i).expect("ok").temp, moved, "没挪 ⇒ 不动");
    assert!(matches!(mv("zz", 1), Err(RotationTempErr::NotListed(_))));
    mv("api", 0).expect("第一格 ⇒ 现在用");
    assert_eq!(ctx.hop.store.now().sessions[S1].current, "api");
}

/// ★ 「现在用」：照发得了（`reachable`）⇒ 当场换过去、放进拖出来的顺序最前、记一条；用不上（用满 · 需登录这一类）⇒ 不换，
/// 拒的那一句整句写好（号名 ＋ 那个号事实上的那一句，两端照摆）。
/// 策略的上限不拦它（a 用到 85 也照换回 a）；本地记着被拒也不拦（那只给自动挑号当参考）。
#[test]
fn use_now_is_stopped_only_by_facts() {
    let home = Home::new("usenow");
    let ctx = home.ctx();
    home.saw(&ctx, S1);
    let back = now() + 600;
    seen(&ctx, "b", 1.0, None);
    let go = |account: &str| {
        use_now_with(
            &ctx,
            &home.own(),
            &RotationUseNowReq {
                sid: S1.into(),
                account: account.into(),
            },
            now(),
            &crate::common::time::Tz::default(),
        )
    };
    let agent = ctx.hop.store.now().sessions[S1].agent.clone();
    let fact = ctx.hop.fact_one(
        &agent,
        &ctx.hop.book(),
        "b",
        &ctx.row(&agent),
        now(),
        &crate::common::time::Tz::default(),
    );
    let why = fact.blocked.expect("b 事实上发不出去").text;
    match go("b") {
        Err(RotationUseNowErr::Unusable(said)) => assert_eq!(
            said,
            copy_text("rot.acct.refused", &[("account", "b"), ("why", &why)]).into(),
            "拒的那一句是整句：号名 ＋ 事实那一句"
        ),
        other => panic!("该拒：{other:?}"),
    }
    assert_eq!(ctx.hop.store.now().sessions[S1].current, "a");
    go("api").expect("换");
    let s = ctx.hop.store.now().sessions[S1].clone();
    assert_eq!(
        (s.current.as_str(), s.temp.first().map(String::as_str)),
        ("api", Some("api"))
    );
    assert_eq!(s.log.last().map(|l| &l.cause), Some(&book::Cause::UseNow));
    seen(&ctx, "a", 0.85, None);
    go("a").expect("策略的上限不拦");
    go("api").expect("换");
    seen(&ctx, "a", 0.0, Some(back));
    go("a").expect("本地记的被拒不拦点名的号");
}

/// ★ 「现在用」被拒时说的是真正挡住它的那一样：号本地记着被拒（到得更晚）又用满了 ⇒ 说用满、到那一窗重置，不说被拒。
#[test]
fn a_use_now_refusal_names_what_really_blocks_it() {
    let home = Home::new("usenow-why");
    let ctx = home.ctx();
    home.saw(&ctx, S1);
    let reset = now() + 3_600;
    seen(&ctx, "b", 1.0, None);
    seen(&ctx, "b", 0.0, Some(now() + 7_200));
    let agent = ctx.hop.store.now().sessions[S1].agent.clone();
    let blocked = ctx
        .hop
        .fact_one(
            &agent,
            &ctx.hop.book(),
            "b",
            &ctx.row(&agent),
            now(),
            &crate::common::time::Tz::default(),
        )
        .blocked
        .expect("b 用不上");
    assert_eq!(
        (blocked.why, blocked.until),
        (backend_accounts::quota::facts::FactWhy::Used, Some(reset)),
        "被拒挡不住点名的号，挡住它的是用满"
    );
    match use_now_with(
        &ctx,
        &home.own(),
        &RotationUseNowReq {
            sid: S1.into(),
            account: "b".into(),
        },
        now(),
        &crate::common::time::Tz::default(),
    ) {
        Err(RotationUseNowErr::Unusable(said)) => assert_eq!(
            said,
            copy_text(
                "rot.acct.refused",
                &[("account", "b"), ("why", &blocked.text)]
            )
            .into()
        ),
        other => panic!("该拒：{other:?}"),
    }
}

/// ★ 「现在用」认的号表同轮换那一张：账号库里合成的账号 0 不在里头 ⇒ `not_listed`（库里有它那一行也拒）。
#[test]
fn use_now_refuses_the_bare_account() {
    let home = Home::new("usenow-bare");
    let mut ctx = home.ctx();
    let inner = std::sync::Arc::clone(&ctx.hop.book);
    ctx.hop.book = std::sync::Arc::new(move |h: &std::path::Path| {
        let mut lib = inner(h)?;
        lib.accounts
            .push(backend_accounts::relay::rotate::test_support::book_row(
                acct_core::BARE_ACCOUNT,
                None,
                false,
            ));
        Some(lib)
    });
    home.saw(&ctx, S1);
    let r = use_now_with(
        &ctx,
        &home.own(),
        &RotationUseNowReq {
            sid: S1.into(),
            account: acct_core::BARE_ACCOUNT.into(),
        },
        now(),
        &crate::common::time::Tz::default(),
    );
    assert!(matches!(r, Err(RotationUseNowErr::NotListed(_))), "{r:?}");
    assert_eq!(ctx.hop.store.now().sessions[S1].current, "a");
}

/// ★ 不轮换的会话「现在用」照常：换过去、记一条手动换号，视图第一格跟着是它。
#[test]
fn use_now_works_without_a_strategy() {
    let home = Home::new("usenow-none");
    let ctx = home.ctx();
    home.saw(&ctx, S1);
    home.load(&ctx, S1, None);
    use_now_with(
        &ctx,
        &home.own(),
        &RotationUseNowReq {
            sid: S1.into(),
            account: "b".into(),
        },
        now(),
        &crate::common::time::Tz::default(),
    )
    .expect("不轮换也换得了");
    let s = ctx.hop.store.now().sessions[S1].clone();
    assert_eq!(s.pool, None, "换号没让会话进池子");
    assert_eq!(s.current, "b");
    assert_eq!(s.log.last().map(|l| &l.cause), Some(&book::Cause::UseNow));
    let v =
        crate::faces::accounts::rotation::rotation_view_face::tests::session_view(&ctx, &home, S1);
    assert_eq!(v.lineup.first().map(|l| l.account.as_str()), Some("b"));
}

/// ★ 去掉一个号的勾 ⇒ 一判当它用不了（a 用满也不换到它）、
/// 「现在用」它被拦、顺序里沉底、推演那一行整行「不用」；再勾上就恢复。
#[test]
fn an_account_left_out_for_this_session_is_not_used() {
    let home = Home::new("off");
    let ctx = home.ctx();
    home.saw(&ctx, S1);
    let op = |op: RotTempOp| temp(&ctx, &home, op).expect("ok");
    let got = op(RotTempOp::Off {
        account: "b".into(),
        off: true,
    });
    assert_eq!(got.off, ["b"]);
    home.copy_of(&ctx, S1, |c| {
        c.settings = serde_json::json!({"caps": {}, "capKind": "soft",
            "accounts": [{"start": true}, {"id": "b"}, {"id": "api"}]});
    });
    op(RotTempOp::Clear);
    seen(&ctx, "a", 1.0, None);
    let v = crate::faces::accounts::rotation::rotation_view_face::view_with(
        &ctx,
        &crate::faces::accounts::rotation::rotation_view_face::RotationViewReq {
            target: crate::faces::accounts::rotation::rotation_view_face::RotTarget::Session {
                sid: S1.into(),
            },
            hours: None,
            limit: None,
            saw_changed: None,
        },
        now(),
        &crate::common::time::Tz::default(),
        &home.alive(),
    )
    .expect("ok");
    let pick = v.decision.as_ref().and_then(|d| d.pick.clone());
    assert_eq!(pick.as_deref(), Some("api"), "去掉的号不该被换上");
    assert_eq!(v.off, ["b"]);
    assert_eq!(
        v.lineup.first().map(|l| l.account.as_str()),
        Some("a"),
        "第一格是在用的号"
    );
    let at = |x: &str| {
        v.lineup
            .iter()
            .position(|a| a.account == x)
            .expect("在顺序里")
    };
    assert!(at("api") < at("b"), "去掉的沉底：{:?}", v.lineup);
    match use_now_with(
        &ctx,
        &home.own(),
        &RotationUseNowReq {
            sid: S1.into(),
            account: "b".into(),
        },
        now(),
        &crate::common::time::Tz::default(),
    ) {
        Err(RotationUseNowErr::Unusable(said)) => {
            assert_eq!(
                said,
                copy_text("beRotation.edit.offNow", &[("acct", "b")]).into()
            )
        }
        other => panic!("该拦：{other:?}"),
    }
    assert!(op(RotTempOp::Off {
        account: "b".into(),
        off: false,
    })
    .off
    .is_empty());
}

/// ★ 号按（家, 号名）认：号表里只有别家有的号名 ⇒「现在用」· 拖它 都回 `not_listed`（别家那个号不当本家的号）；
/// 别家另有一个同名的号不碍本家那一个（本家的 `api` 照常换得过去）。别家照注册表里另一家声明了账号面的取，不写哪一家。
#[test]
fn use_now_and_temp_know_the_account_by_family() {
    let home = Home::new("usenow-family");
    let mut ctx = home.ctx();
    home.saw(&ctx, S1);
    let agent = ctx.hop.store.now().sessions[S1].agent.clone();
    let other = crate::agents::REGISTRY
        .iter()
        .filter(|a| a.accounts.is_some())
        .find(|a| a.launch.is_some_and(|l| l.adapter_id != agent))
        .map(|a| a.kind)
        .expect("注册表里另有一家声明了账号面");
    let dir = home.root.join("accts-other");
    let inner = std::sync::Arc::clone(&ctx.hop.book);
    ctx.hop.book = std::sync::Arc::new(move |h: &std::path::Path| {
        let mut lib = inner(h)?;
        for id in ["z", "api"] {
            lib.accounts.insert(
                0,
                acct_core::ManifestAccount {
                    agent: Some(other.to_string()),
                    ..backend_accounts::relay::rotate::test_support::book_row(
                        id,
                        Some(dir.join(id)),
                        false,
                    )
                },
            );
        }
        Some(lib)
    });
    let go = |account: &str| {
        use_now_with(
            &ctx,
            &home.own(),
            &RotationUseNowReq {
                sid: S1.into(),
                account: account.into(),
            },
            now(),
            &crate::common::time::Tz::default(),
        )
    };
    assert!(
        matches!(go("z"), Err(RotationUseNowErr::NotListed(_))),
        "只别家有的号名"
    );
    assert!(
        matches!(
            temp(
                &ctx,
                &home,
                RotTempOp::Off {
                    account: "z".into(),
                    off: true,
                }
            ),
            Err(RotationTempErr::NotListed(_))
        ),
        "拖 · 去掉也认本家"
    );
    assert_eq!(ctx.hop.store.now().sessions[S1].current, "a");
    go("api").expect("本家的 api 照常换得过去");
    assert_eq!(ctx.hop.store.now().sessions[S1].current, "api");
}

/// ★ 两家同名、本家那个号用不了 ⇒ 被拒那一句（`rot.acct.refused`）与先不用那一句（`beRotation.edit.offNow`）里的号名带这一家的叫法
/// （`acct.verdict.ofAgent`），分得出说的是哪一家的；别家没有同名的（上面几条）⇒ 只写号名。
#[test]
fn a_refusal_names_the_family_when_another_family_has_the_same_name() {
    let home = Home::new("usenow-samename");
    let mut ctx = home.ctx();
    home.saw(&ctx, S1);
    let agent = ctx.hop.store.now().sessions[S1].agent.clone();
    let other = crate::agents::REGISTRY
        .iter()
        .filter(|a| a.accounts.is_some())
        .find(|a| a.launch.is_some_and(|l| l.adapter_id != agent))
        .map(|a| a.kind)
        .expect("注册表里另有一家声明了账号面");
    let dir = home.root.join("accts-other");
    let inner = std::sync::Arc::clone(&ctx.hop.book);
    ctx.hop.book = std::sync::Arc::new(move |h: &std::path::Path| {
        let mut lib = inner(h)?;
        lib.accounts.push(acct_core::ManifestAccount {
            agent: Some(other.to_string()),
            ..backend_accounts::relay::rotate::test_support::book_row(
                "b",
                Some(dir.join("b")),
                false,
            )
        });
        Some(lib)
    });
    seen(&ctx, "b", 1.0, None);
    let go = || {
        use_now_with(
            &ctx,
            &home.own(),
            &RotationUseNowReq {
                sid: S1.into(),
                account: "b".into(),
            },
            now(),
            &crate::common::time::Tz::default(),
        )
    };
    let family = crate::agents::family_said_among(
        crate::agents::REGISTRY,
        crate::agents::kind_of_route_among(crate::agents::REGISTRY, &agent),
    );
    let named = copy_text(
        "acct.verdict.ofAgent",
        &[("account", "b"), ("agent", &family)],
    );
    let why = ctx
        .hop
        .fact_one(
            &agent,
            &ctx.hop.book(),
            "b",
            &ctx.row(&agent),
            now(),
            &crate::common::time::Tz::default(),
        )
        .blocked
        .expect("本家的 b 事实上发不出去")
        .text;
    match go() {
        Err(RotationUseNowErr::Unusable(said)) => assert_eq!(
            said,
            copy_text("rot.acct.refused", &[("account", &named), ("why", &why)]).into()
        ),
        other => panic!("该拒：{other:?}"),
    }
    temp(
        &ctx,
        &home,
        RotTempOp::Off {
            account: "b".into(),
            off: true,
        },
    )
    .expect("先不用本家的 b");
    match go() {
        Err(RotationUseNowErr::Unusable(said)) => assert_eq!(
            said,
            copy_text("beRotation.edit.offNow", &[("acct", &named)]).into()
        ),
        other => panic!("该拦：{other:?}"),
    }
}
