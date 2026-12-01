//! 轮换的读（第五版）：策略目录 · 一个会话 / 一份策略此刻的四块 · `quota-read`（显示态）。临时家目录、假凭据、不起中转。
//! 这里的 [`Home`] 也给写那一组（`rotation_edit_face_tests`）用。

use super::*;
use crate::faces::accounts::rotation::rotation_edit_face::{forget_preset_with, preset_with};
use crate::faces::accounts::rotation::rotation_face::quota_read_with;
use backend_accounts::quota::ledger::{self, Ledger};
use backend_accounts::relay::rotate::Hop;
use backend_accounts::rotation::setup::shelf;
use backend_accounts::rotation::{self, RotationStore};
use serde_json::json;
use std::sync::Arc;

pub(crate) const UUID_B: &str = "bbbbbbbb-2222-4222-8222-bbbbbbbbbbbb";
pub(crate) const B_TOKEN: &str = "fake-access-of-b";
const B_REFRESH: &str = "fake-refresh-of-b";
pub(crate) const S1: &str = "11111111-1111-4111-8111-111111111111";
pub(crate) const S2: &str = "22222222-2222-4222-8222-222222222222";

/// 判据的「此刻」：钉死一刻（2026-01-15 03:00 UTC，不在整两点上：过去那一截里要有一格刻度），不读墙钟。往前两小时 · 往后十二小时（01:00–15:00） · 停发到一小时后都落在同一天（UTC），
/// 钟面一律只写 `HH:MM`；读墙钟时每天 UTC 23 点那一小时「停发到几点」跨了零点、带上日期，判据就红。
/// 产品那一侧的钟都从入口交进来（`view_with` · `preset_with` · `record_seen` 的 `now`）。
pub(crate) fn now() -> u64 {
    1_768_446_000
}

fn dead_token_endpoint() -> backend_accounts::oauth::TokenEndpoint {
    let port = ssh_dial::refusing_port::refusing_port();
    backend_accounts::oauth::TokenEndpoint {
        base: crate::relay::base_of(&format!("http://127.0.0.1:{port}")).expect("base"),
        rest: "/v1/oauth/token".into(),
        deadline: std::time::Duration::from_millis(2_000),
    }
}

/// 一个家：账号库 a（开会话的号）· b（有登录）· c（没登录）· api（按量号，key 表里有）；策略目录里放三份判据夹具
/// （`by-list` · `by-reset` · `third`，用户自己的），新会话用 `by-list`。
pub(crate) struct Home {
    pub(crate) root: std::path::PathBuf,
    pub(crate) live: Arc<std::sync::Mutex<std::collections::BTreeSet<String>>>,
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

impl Home {
    pub(crate) fn new(tag: &str) -> Self {
        let root = std::env::temp_dir().join(format!("ccm-rotface5-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let far = (now() + 3600) * 1000;
        for (id, uuid) in [("a", "aaaaaaaa-1111-4111-8111-aaaaaaaaaaaa"), ("b", UUID_B)] {
            let d = root.join("accts").join(id);
            std::fs::create_dir_all(&d).expect("mkdir");
            std::fs::write(
                d.join(".credentials.json"),
                format!("{{\"claudeAiOauth\":{{\"accessToken\":\"fake-access-of-{id}\",\"refreshToken\":\"fake-refresh-of-{id}\",\"expiresAt\":{far}}}}}"),
            )
            .expect("creds");
            std::fs::write(
                d.join(".claude.json"),
                format!("{{\"oauthAccount\":{{\"accountUuid\":\"{uuid}\"}}}}"),
            )
            .expect("identity");
        }
        std::fs::create_dir_all(root.join("accts").join("c")).expect("mkdir");
        let h = Self {
            root,
            live: Arc::default(),
        };
        let m = backend_accounts::rotation::setup::samples::of;
        let (list, third, reset) = (m(0).to_string(), m(0).to_string(), m(1).to_string());
        for (id, text) in [("by-list", list), ("by-reset", reset), ("third", third)] {
            shelf::write_file(&h.own(), id, &text).expect("写策略");
        }
        h.ctx()
            .setup
            .adopt(&h.own(), Some("by-list"))
            .expect("新会话用哪份");
        h
    }

    pub(crate) fn own(&self) -> crate::platform::fs::Own {
        crate::platform::fs::Own::issue_data_at(&self.root)
    }

    pub(crate) fn ctx(&self) -> Ctx {
        let accts = self.root.join("accts");
        Ctx {
            setup: Arc::new(backend_accounts::rotation::setup::uses::Setup::of(
                Arc::new(RotationStore::at(Some(self.root.join(rotation::FILE_NAME)))),
            )),
            hop: Hop::new(
                Arc::new(RotationStore::at(Some(self.root.join(rotation::FILE_NAME)))),
                Arc::new(Ledger::at(Some(self.root.join(ledger::FILE_NAME)))),
                Some(self.root.clone()),
                Arc::new(move |_| {
                    Some(acct_core::AccountBook {
                        accounts: [("a", false), ("b", false), ("c", false), ("api", true)]
                            .iter()
                            .map(|(id, api)| {
                                backend_accounts::relay::rotate::test_support::book_row(
                                    id,
                                    Some(accts.join(id)),
                                    *api,
                                )
                            })
                            .collect(),
                    })
                }),
                {
                    let live = Arc::clone(&self.live);
                    backend_accounts::relay::rotate::HistoryPorts {
                        live: Arc::new(move || live.lock().expect("lock").clone()),
                        once: std::sync::Arc::new(|_: &str| false),
                        ring: Arc::new(|| {}),
                    }
                },
                Some(dead_token_endpoint()),
            ),
            rows: Box::new(|_, a| {
                (a == "api")
                    .then_some(crate::faces::accounts::rotation::rotation_face::KeyRow::REACH)
            }),
        }
    }

    /// 中转第一次看见这个会话（开它的号 a）。
    pub(crate) fn saw(&self, ctx: &Ctx, sid: &str) {
        rotation::relay_change(&ctx.hop.store, &self.own(), |b| {
            b.saw(sid, "claude-code", "a", true, now())
        })
        .expect("write");
        self.live.lock().expect("lock").insert(sid.to_string());
    }

    /// 这台载入 `id` 那份此刻的版本（「本机用」选它；同一份 ＝ 载入新版）、这条会话进本机池；`None` ⇒ 这条会话不轮换。
    pub(crate) fn load(&self, ctx: &Ctx, sid: &str, id: Option<&str>) {
        use crate::faces::accounts::rotation::rotation_edit_face::{
            join_with, plan_with, RotationJoinReq, RotationPlanReq,
        };
        if let Some(id) = id {
            plan_with(
                ctx,
                &self.own(),
                &RotationPlanReq {
                    strategy: Some(id.to_string()),
                },
            )
            .expect("载入");
        }
        join_with(
            ctx,
            &self.own(),
            &RotationJoinReq {
                sid: sid.into(),
                pool: id.map(|_| cmd_wire::accounts::rotation::RotJoin::Machine),
            },
        )
        .expect("进本机池 · 不轮换");
    }

    /// 动一下这个会话载入的那份副本（判据造「副本跟文件不一样」）。
    pub(crate) fn copy_of(&self, ctx: &Ctx, sid: &str, f: impl FnOnce(&mut book::Copy)) {
        rotation::face_change(&ctx.hop.store, &self.own(), |b| {
            assert!(
                b.sessions
                    .get(sid)
                    .is_some_and(|s| s.pool == Some(book::Join::Machine)),
                "会话进了本机池"
            );
            f(b.plan
                .as_mut()
                .map(std::sync::Arc::make_mut)
                .expect("这台载入了一份"))
        })
        .expect("w");
    }

    /// 那份策略文件换一份设置（只重写头）。
    pub(crate) fn settings_of(&self, id: &str, settings: serde_json::Value) {
        let path = self.root.join(shelf::DIR_NAME).join(format!("{id}.rhai"));
        let src = std::fs::read_to_string(path).expect("读");
        let mut head = backend_accounts::rotation::setup::script::parse(&src)
            .expect("读得懂")
            .head;
        head.settings = settings;
        let text = backend_accounts::rotation::setup::script::with_head(&src, &head).expect("头");
        shelf::write_file(&self.own(), id, &text).expect("写");
    }

    pub(crate) fn alive(&self) -> impl Fn(&str) -> bool + '_ {
        move |sid: &str| self.live.lock().expect("lock").contains(sid)
    }
}

/// 额度账上记一条：`account` 的 5 小时窗用到 `used_5h`（0–1）；`refused_until` 有 ⇒ 被拒到那一刻。
pub(crate) fn seen(ctx: &Ctx, account: &str, used_5h: f64, refused_until: Option<u64>) {
    seen_resetting(ctx, account, used_5h, refused_until, now() + 3_600);
}

/// 同 [`seen`]，5 小时窗在 `resets_at` 重置。
pub(crate) fn seen_resetting(
    ctx: &Ctx,
    account: &str,
    used_5h: f64,
    refused_until: Option<u64>,
    resets_at: u64,
) {
    use crate::agents::{QuotaReading, QuotaStatus, QuotaWindow};
    let now = now();
    let r = match refused_until {
        Some(t) => QuotaReading {
            status: None,
            refused: true,
            limiting: None,
            resets_at: Some(t),
            windows: Vec::new(),
            overage: None,
        },
        None => QuotaReading {
            status: Some(QuotaStatus::Allowed),
            refused: false,
            limiting: Some("five_hour".into()),
            resets_at: Some(resets_at),
            windows: vec![QuotaWindow {
                name: "five_hour".into(),
                used: Some(used_5h),
                resets_at: Some(resets_at),
                warned_at: None,
            }],
            overage: None,
        },
    };
    let own = crate::platform::fs::Own::issue_data_at(
        ctx.hop
            .quota
            .path()
            .and_then(std::path::Path::parent)
            .expect("有落点"),
    );
    ledger::record_seen(&ctx.hop.quota, &own, None, "claude-code", account, r, now);
}

pub(crate) fn session_view(ctx: &Ctx, home: &Home, sid: &str) -> RotationViewReply {
    view_with(
        ctx,
        &RotationViewReq {
            target: RotTarget::Session { sid: sid.into() },
            hours: None,
            limit: None,
            saw_changed: None,
        },
        now(),
        &crate::common::time::Tz::default(),
        &home.alive(),
    )
    .expect("读得到")
}

// ── rotation-strategies ─────────────────────────────────────────────────────────

/// ★ 策略目录：用户的每一份都列着；本机用的那份带标；在用只数活会话；读不懂的照列、带第几行。
#[test]
fn the_strategy_list_shows_every_file_with_who_uses_it() {
    let home = Home::new("list");
    let ctx = home.ctx();
    home.saw(&ctx, S1);
    home.saw(&ctx, S2);
    home.live.lock().expect("lock").remove(S2);
    std::fs::write(
        home.root.join("strategies/broken.rhai"),
        "/*--- rotation\n{\"format\": 5}\n---*/\n",
    )
    .expect("w");
    let got = strategies_with(&ctx, &RotationStrategiesReq::default(), &home.alive());
    let ids: Vec<&str> = got.strategies.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["broken", "by-list", "by-reset", "third"]);
    let lo = &got.strategies[1];
    assert!(lo.plan && lo.error.is_none());
    assert_eq!(lo.summary, "换号时按账号列表顺序。", "说明的第一行");
    assert_eq!(got.strategies[0].summary, "");
    assert!(got.strategies[0].error.is_some(), "读不懂的没带原因");
    assert_eq!(got.plan, "by-list");
    // 能不能删由后端判（与 `rotation-strategy-delete` 拒的同一处、同一句）：活会话在用 ⇒ 不能删、说几个、谁在用（走了的不算）。
    assert_eq!(
        (
            lo.remove.enabled,
            lo.remove.why.clone(),
            lo.remove.who.clone()
        ),
        (
            false,
            Some(copy_core::copy_text(
                "beRotation.strategy.inUse",
                &[("n", "1")]
            )),
            Some(S1[..8].to_string())
        ),
        "在用的那份"
    );
    let free = &got.strategies[2];
    assert_eq!(
        (
            free.remove.enabled,
            free.remove.why.as_deref(),
            free.remove.who.as_deref()
        ),
        (true, None, None),
        "没人用、也不是新会话用的那份 ⇒ 能删"
    );
    // 没有活会话在用、但新会话用它 ⇒ 照样不能删，那一句同删命令拒的。
    home.live.lock().expect("lock").remove(S1);
    let got = strategies_with(&ctx, &RotationStrategiesReq::default(), &home.alive());
    let lo = &got.strategies[1];
    assert_eq!(
        (
            lo.remove.enabled,
            lo.remove.why.clone(),
            lo.remove.who.as_deref()
        ),
        (
            false,
            Some(copy_core::copy_text("beRotation.edit.planHere", &[])),
            None
        ),
        "新会话用的那份"
    );
}

/// ★ 编辑小窗底行整句由后端写：改的是哪份 ＋ 没有会话在用（有会话还在用旧版 ⇒ 那一条提示的那一句）；两端照摆。
#[test]
fn the_editor_foot_is_one_written_line() {
    let home = Home::new("foot");
    let ctx = home.ctx();
    let v = strategy_view(&ctx, &home, "by-list");
    let sep = copy_core::copy_text("kit.text.sep", &[]);
    assert_eq!(
        v.foot.as_deref(),
        Some(
            format!(
                "{}{sep}{}",
                copy_core::copy_text("rot.pane.foot", &[("name", "by-list")]),
                copy_core::copy_text("rot.pane.noUse", &[])
            )
            .as_str()
        )
    );
}

// ── rotation-view ──────────────────────────────────────────────────────────────

/// ★ 一个会话的四块：照它用的那份策略 · 声明 · 生效的设置 · 每个号的事实（号列表的在前）· 这一判 · 推演。
/// 用的那份文件没了 ⇒ 照兜底判、提示「策略出错」。
#[test]
fn a_session_view_carries_everything_the_four_blocks_draw() {
    let home = Home::new("view");
    let ctx = home.ctx();
    home.saw(&ctx, S1);
    seen(&ctx, "a", 0.4, None);
    let v = session_view(&ctx, &home, S1);
    let st = v.strategy.as_ref().expect("在轮换");
    assert_eq!(st.id, "by-list");
    assert_eq!(
        v.board.rows[0]
            .cells
            .iter()
            .map(|c| c.key.as_str())
            .collect::<Vec<_>>(),
        ["caps", "caps", "capKind", "fallback", "delay", "stint"],
        "照号列表那份的声明（用量上限两窗 · 上限类型 · 耗尽后启用 · 启用延迟 · 单次用量上限）"
    );
    assert!(v.board.all.is_empty());
    assert_eq!((v.start.as_str(), v.current.as_str()), ("a", "a"));
    assert_eq!(
        v.title.as_deref(),
        Some(&S1[..8]),
        "这台记录树里没有它 ⇒ 会话 id 前 8 位"
    );
    assert_eq!(v.accounts[0].fact.account, "a", "号列表里的在前");
    // 每个号身上带号牌（界面不再另问账号清单去对）：号色照账号库那一格（库里没有这个号 ⇒ 不给，三端画中性，不按名字补一个像真的色），号名同额度那几处，号牌字同号行那一格。
    let plate = &v.accounts[0].plate;
    assert_eq!(
        (plate.color, plate.label.0.as_str(), plate.text.0.as_str()),
        (None, "a", "a")
    );
    assert_eq!(v.listed, 1);
    assert_eq!(
        v.decision.as_ref().and_then(|d| d.pick.as_deref()),
        Some("a")
    );
    assert!(
        v.hints
            .iter()
            .all(|h| matches!(h.hint, RotHint::TzUnknown { .. })),
        "{:?}",
        v.hints
    );

    home.copy_of(&ctx, S1, |c| {
        c.code = "fn decide(ctx) { throw \"boom\"; }".into();
        c.rev = "h:boom".into();
    });
    let v = session_view(&ctx, &home, S1);
    assert!(
        v.hints
            .iter()
            .any(|h| matches!(h.hint, RotHint::StrategyError { .. }) && h.text.contains("by-list")),
        "{:?}",
        v.hints
    );
    assert_eq!(
        v.decision.as_ref().and_then(|d| d.pick.as_deref()),
        Some("a"),
        "兜底：此刻的号发得出去就照用"
    );

    // 不轮换的会话：没有策略、不判不推演；号照样一号一行（手动换号照常），第一格在用，一行都不可拖、不写「下一个」。
    home.load(&ctx, S1, None);
    let v = session_view(&ctx, &home, S1);
    assert!(v.strategy.is_none() && v.decision.is_none() && v.timeline.is_none());
    assert_eq!((v.start.as_str(), v.current.as_str()), ("a", "a"));
    let mut all: Vec<_> = v.accounts.iter().map(|a| a.fact.account.as_str()).collect();
    all.sort_unstable();
    assert_eq!(
        (all, v.listed),
        (vec!["a", "api", "b", "c"], 0),
        "不轮换也带这台全部号的号牌，不算在号列表里"
    );
    let line: Vec<_> = v.lineup.iter().map(|l| l.account.as_str()).collect();
    assert_eq!(line.first(), Some(&"a"), "第一格是在用的号：{line:?}");
    assert_eq!(line.len(), 4, "每个号一行：{line:?}");
    assert!(v.lineup.iter().all(|l| !l.movable), "不轮换没有先后可拖");
    assert_eq!(
        v.can,
        Some(RotCan {
            reorder: false,
            off: false
        }),
        "不轮换：不拖 · 不出「先不用」（后端判，界面照摆）"
    );
    let next = copy_text("beRotation.line.next", &[]);
    assert!(
        v.lineup.iter().all(|l| !l.state.starts_with(&next)),
        "不轮换不写「下一个」：{:?}",
        v.lineup
    );
    assert_eq!(v.lineup[0].group, RotGroup::Use);

    // 记录树里有它 ⇒ 顶栏写那条会话的名字（第一句），不轮换的那一形也带。写这台的记录树 ⇒ 先拿那把锁。
    // 记录树是这台进程共用的：用一个别的测试都不用的会话号（用 S1 的话，并行的别条读名字时会读到这一句）。
    const TITLED: &str = "33333333-3333-4333-8333-333333333333";
    home.saw(&ctx, TITLED);
    home.load(&ctx, TITLED, None);
    let _tree = crate::history::history_list::test_support::MACHINE_TREE.blocking_lock();
    let dir = crate::agents::local_homes()
        .iter()
        .find_map(crate::agents::AgentHome::records_root)
        .expect("有记录树")
        .join("-p");
    std::fs::create_dir_all(&dir).unwrap();
    let rec = dir.join(format!("{TITLED}.jsonl"));
    std::fs::write(
        &rec,
        "{\"type\":\"user\",\"uuid\":\"u\",\"timestamp\":\"2026-01-01T00:00:00.000Z\",\"message\":{\"role\":\"user\",\"content\":\"整理报表\"}}\n",
    )
    .unwrap();
    let v = session_view(&ctx, &home, TITLED);
    std::fs::remove_file(&rec).ok();
    assert_eq!(v.title.as_deref(), Some("整理报表"));
}

/// ★ 设置页那一形：照文件此刻的设置判、推演（不写盘）；没有那一份 ⇒ `no_strategy`；没见过的会话 ⇒ `no_session`。
#[test]
fn a_strategy_view_reads_the_file_as_it_is_now() {
    let home = Home::new("page");
    let ctx = home.ctx();
    let req = |id: &str| RotationViewReq {
        target: RotTarget::Strategy {
            strategy: id.into(),
        },
        hours: Some(24),
        limit: None,
        saw_changed: None,
    };
    let settings =
        json!({"caps": {}, "capKind": "hard", "accounts": [{"start": true}, {"id": "b"}]});
    home.settings_of("by-list", settings);
    let v = view_with(
        &ctx,
        &req("by-list"),
        now(),
        &crate::common::time::Tz::default(),
        &home.alive(),
    )
    .expect("ok");
    assert_eq!(v.listed, 2, "照文件此刻的号列表");
    assert!(
        v.lineup.is_empty() && v.timeline.is_some(),
        "设置页没有会话、带推演"
    );
    assert!(matches!(
        view_with(
            &ctx,
            &req("nope"),
            now(),
            &crate::common::time::Tz::default(),
            &home.alive()
        ),
        Err(RotationViewErr::NoStrategy(_))
    ));
    assert!(matches!(
        view_with(
            &ctx,
            &RotationViewReq {
                target: RotTarget::Session { sid: S2.into() },
                hours: None,
                limit: None,
                saw_changed: None,
            },
            now(),
            &crate::common::time::Tz::default(),
            &home.alive()
        ),
        Err(RotationViewErr::NoSession(_))
    ));
}

// ── session-new 起之前那一笔 ─────────────────────────────────────────────────────

/// ★ 线上只认 kind：起之前记那一笔时，后端里面的路由名当 `agent` 交来 ⇒ `bad_args`，账本里一条都不记。
#[test]
fn a_preset_session_does_not_take_a_route_name_as_an_agent() {
    let home = Home::new("preset-route");
    let ctx = home.ctx();
    let route = crate::agents::claudecode::UPSTREAM.route_id;
    assert_ne!(route, crate::agents::claudecode::AGENT_KIND);
    assert_eq!(
        preset_with(&ctx, &home.own(), S1, route, now()).map_err(|e| e.code),
        Err(Some("bad_args".to_string()))
    );
    assert!(!ctx.hop.store.now().sessions.contains_key(S1));
}

/// 这个会话照哪份判（id；不轮换 · 本机池没载入 ⇒ 缺）。
pub(crate) fn used(ctx: &Ctx, sid: &str) -> Option<String> {
    let b = ctx.hop.store.now();
    b.plan_for(&b.sessions[sid]).map(|c| c.id.clone())
}

/// ★ 新会话框关了「轮换」（`noRotation`）：起之前写成不轮换的会话；起不成撤掉那一条。
#[test]
fn a_preset_session_can_be_written_as_not_rotating() {
    let home = Home::new("preset-none");
    let ctx = home.ctx();
    preset_with(&ctx, &home.own(), S1, "claude", now()).expect("ok");
    home.saw(&ctx, S1);
    assert_eq!(used(&ctx, S1), None);
    let v = session_view(&ctx, &home, S1);
    assert!(v.strategy.is_none(), "起成了不轮换的会话");
    forget_preset_with(&ctx, &home.own(), S1);
    assert!(!ctx.hop.store.now().sessions.contains_key(S1), "起不成撤掉");
}

/// ★ 时刻的字由后端写（界面不换算时刻）：此刻 · 刻度 · 换号时刻 · 每号行每段的起点（设置页那一形的推演）· 停发到几点；每段还带剩多少（事实）。
#[test]
fn a_view_writes_every_time_it_carries() {
    let home = Home::new("view-texts");
    let ctx = home.ctx();
    home.saw(&ctx, S1);
    seen(&ctx, "a", 0.4, None);
    home.settings_of(
        "by-list",
        json!({"caps": {}, "capKind": "hard", "accounts": [{"start": true}, {"id": "a"}]}),
    );
    let v = strategy_view(&ctx, &home, "by-list");
    let hm = |t: &str| t.len() == 5 && t.as_bytes()[2] == b':';
    assert!(hm(&v.now_text), "{}", v.now_text);
    let tl = v.timeline.as_ref().expect("推演");
    // 03:00–15:00（UTC）这一截里每个整两点一格：04:00 起到 14:00。
    let want: Vec<(u64, String)> = (0..6u64)
        .map(|k| (now() + 3600 + k * 7200, format!("{:02}:00", 4 + 2 * k)))
        .collect();
    let got: Vec<(u64, String)> = tl.ticks.iter().map(|t| (t.at, t.text.clone())).collect();
    assert_eq!(got, want, "12 小时每 2 小时一格");
    for w in tl.switches.iter() {
        assert!(hm(&w.at_text), "{w:?}");
    }
    let seg = &tl
        .lanes
        .iter()
        .find(|l| l.account == "a")
        .expect("a 那一行")
        .segs[0];
    assert_eq!(seg.text, "剩 60%", "剩 ＝ 100 − 两窗里用得多的：{seg:?}");

    // 停发：到几点那一刻也写好。
    seen(&ctx, "a", 1.0, Some(now() + 3600));
    let v = session_view(&ctx, &home, S1);
    let said = v
        .hints
        .iter()
        .find_map(|h| matches!(h.hint, RotHint::Hold { .. }).then(|| h.text.clone()))
        .expect("停发");
    let at = crate::common::time::TextClock::new(now(), &Default::default())
        .text(now() + 3600)
        .0;
    assert!(hm(&at), "{at}");
    let dur = copy_core::short_duration(3_600_000);
    let rel = copy_core::rel_duration(3_600_000).expect("一小时说得出");
    assert!(
        said.contains(&at) && said.contains(&dur) && !said.contains("{dur}"),
        "停发那一句写好了到几点、还有多久（两端照摆，不填）：{said}"
    );
    assert!(
        !said.contains(&rel),
        "「还有」后面只写时长，不带格子里「距今」那个加号：{said}"
    );
    let seat = v.seat.as_ref().expect("在池里");
    assert_eq!(seat.account, None, "停发 ⇒ 没分到号");
    assert_eq!(
        seat.hold.as_deref(),
        Some(copy_core::copy_text("beRotation.seat.holdAt", &[("at", &at)]).as_str()),
        "开关旁那一句「停到几点」也是后端写好的"
    );
}

/// 会话那一形，带看的那一台的时区。
fn session_view_in(
    ctx: &Ctx,
    home: &Home,
    sid: &str,
    tz: &crate::common::time::Tz,
) -> RotationViewReply {
    view_with(
        ctx,
        &RotationViewReq {
            target: RotTarget::Session { sid: sid.into() },
            hours: None,
            limit: None,
            saw_changed: None,
        },
        now(),
        tz,
        &home.alive(),
    )
    .expect("读得到")
}

/// 设置页那一形（照文件此刻的）。
pub(crate) fn strategy_view(ctx: &Ctx, home: &Home, id: &str) -> RotationViewReply {
    view_with(
        ctx,
        &RotationViewReq {
            target: RotTarget::Strategy {
                strategy: id.into(),
            },
            hours: None,
            limit: None,
            saw_changed: None,
        },
        now(),
        &crate::common::time::Tz::default(),
        &home.alive(),
    )
    .expect("读得到")
}

/// ★ 会话那一形只交顺序（一号一行）、不交时间轴：回包里没有 `timeline` 与 `past` 两键；第一行是在用的号（`use`）；
/// 每行右格的字 · 为什么 · 可不可挪都是后端写好的（界面不挑字、不判）；设置页那一形照旧带推演、没有顺序。
#[test]
fn a_session_view_hands_the_order_as_lines_without_a_timeline() {
    let home = Home::new("view-lines");
    let ctx = home.ctx();
    home.saw(&ctx, S1);
    seen(&ctx, "a", 0.4, None);
    home.copy_of(&ctx, S1, |c| {
        c.settings = json!({"caps": {}, "capKind": "soft",
            "accounts": [{"start": true}, {"id": "b"}, {"id": "api"}]});
    });
    seen(&ctx, "b", 0.0, Some(now() + 600));
    let v = session_view(&ctx, &home, S1);
    let wire = serde_json::to_value(&v).expect("json");
    assert!(
        wire.get("timeline").is_none() && wire.get("past").is_none(),
        "会话那一形不带时间轴：{:?}",
        wire.as_object().map(|o| o.keys().collect::<Vec<_>>())
    );
    assert_eq!(wire["lineup"][0]["group"], "use");
    let line = |id: &str| v.lineup.iter().find(|l| l.account == id).expect("在顺序里");
    let first = &v.lineup[0];
    assert_eq!(first.account, v.current);
    assert_eq!(
        (first.state.as_str(), first.movable),
        (copy_text("beRotation.line.use", &[]).as_str(), false)
    );
    let api = line("api");
    assert_eq!(api.group, RotGroup::Next);
    assert!(api.movable && api.stay.is_none());
    assert!(
        api.state
            .starts_with(&copy_text("beRotation.line.next", &[])),
        "第二格写「下一个」：{api:?}"
    );
    let b = line("b");
    let blocked = v
        .accounts
        .iter()
        .find(|x| x.fact.account == "b")
        .and_then(|x| x.fact.blocked.clone())
        .expect("b 被拒");
    assert_eq!(b.group, RotGroup::Out);
    assert_eq!(b.state, blocked.text, "用不了的那一行右格写那台的那一句");
    assert!(!b.movable);
    assert_eq!(
        b.stay.as_deref(),
        Some(copy_text("beRotation.edit.unusable", &[("acct", "b")]).as_str())
    );
    assert!(!v.manual, "没拖过");
    assert_eq!(
        v.can,
        Some(RotCan {
            reorder: true,
            off: true
        }),
        "轮换的会话：能拖 · 能「先不用」"
    );

    // 先不用的号落进「先不用」那一组、不能拖，悬停那一句是后端写的。
    crate::faces::accounts::rotation::rotation_act_face::temp_with(
        &ctx,
        &home.own(),
        &crate::faces::accounts::rotation::rotation_act_face::RotationTempReq {
            sid: S1.into(),
            op: crate::faces::accounts::rotation::rotation_act_face::RotTempOp::Off {
                account: "api".into(),
                off: true,
            },
        },
        now(),
        &crate::common::time::Tz::default(),
    )
    .expect("先不用");
    let v = session_view(&ctx, &home, S1);
    let api = v
        .lineup
        .iter()
        .find(|l| l.account == "api")
        .expect("在顺序里");
    assert_eq!(
        (api.account.as_str(), api.group, api.movable),
        ("api", RotGroup::Off, false)
    );
    assert_eq!(api.state, copy_text("rot.order.groupOff", &[]));
    assert_eq!(
        api.stay.as_deref(),
        Some(copy_text("beRotation.edit.offNow", &[("acct", "api")]).as_str())
    );

    // 设置页：推演照旧，没有顺序。
    let s = strategy_view(&ctx, &home, "by-list");
    assert!(s.timeline.is_some() && s.lineup.is_empty() && !s.manual);
    assert_eq!(s.can, None, "设置页那一形没有会话能做的那几样");
}

/// ★ 「下一个」那一格的钟点由同一份推演出：在用的号推得出几点到上限、换到的正是第二格 ⇒「下一个 · 约 HH:MM」；
/// 推不准（在用的号量不到用速）⇒ 只写「下一个」；接着此刻那段（马上就换）不写钟点。
#[test]
fn the_next_line_says_when_from_the_same_simulation() {
    let face = |t: u64| crate::common::time::hm(crate::common::time::Tz::default().local(t as i64));
    let lines = |next_at: Option<(String, String)>| {
        lines_of(
            &["a".to_string(), "b".to_string(), "c".to_string()],
            &[],
            &|_| true,
            &|_| None,
            &[("b".to_string(), "b 余量多".to_string())],
            Ahead::Strategy { next_at },
        )
    };
    let at = face(now() + 600);
    let got = lines(Some(("b".into(), at.clone())));
    assert_eq!(
        got[1].state,
        copy_text("beRotation.line.nextAt", &[("at", &at)])
    );
    assert_eq!(
        got[1].why.as_deref(),
        Some("b 余量多"),
        "策略写的那一句挂在名下"
    );
    assert_eq!(got[2].state, copy_text("beRotation.line.spare", &[]));
    assert_eq!(lines(None)[1].state, copy_text("beRotation.line.next", &[]));
    assert_eq!(
        lines(Some(("c".into(), at)))[1].state,
        copy_text("beRotation.line.next", &[]),
        "换到的不是第二格 ⇒ 不写钟点"
    );
    // 在用的号本会话先不用：照旧在第一格，右格写「下次判定时换下」。
    let off_now = lines_of(
        &["a".to_string(), "b".to_string()],
        &["a".to_string()],
        &|_| true,
        &|_| None,
        &[],
        Ahead::Strategy { next_at: None },
    );
    assert_eq!(
        (off_now[0].group, off_now[0].state.as_str()),
        (
            RotGroup::Use,
            copy_text("beRotation.line.offUse", &[]).as_str()
        )
    );
}

/// ★ 设置说明写法不合规（标签里写了第二人称）⇒ 那一份的设置页带「说明写法不合规」那一条；合规的那一份不带。
#[test]
fn a_strategy_whose_labels_break_the_copy_rules_carries_the_words_hint() {
    let home = Home::new("view-hint-words");
    let ctx = home.ctx();
    let path = home.root.join(shelf::DIR_NAME).join("by-list.rhai");
    let src = std::fs::read_to_string(path).expect("读");
    let mut head = backend_accounts::rotation::setup::script::parse(&src)
        .expect("读得懂")
        .head;
    head.form[0].label = backend_accounts::rotation::setup::script::Text::One("你的上限".into());
    let text = backend_accounts::rotation::setup::script::with_head(&src, &head).expect("头");
    shelf::write_file(&home.own(), "by-list", &text).expect("写");
    let words = |id: &str| {
        strategy_view(&ctx, &home, id)
            .hints
            .into_iter()
            .find(|h| h.hint == RotHint::WordsBad)
    };
    let bad = words("by-list").expect("说明写法不合规那一条");
    assert_eq!(bad.text, copy_core::copy_text("beRotation.hint.words", &[]));
    assert!(words("by-reset").is_none(), "合规的那一份不带");
}

/// ★ 「时区不明」总带上一个时区（「设时区」设成它）：信封里说了 ⇒ 那个名；`local` ⇒ 这台系统的时区名；
/// 那一侧说不出（没带 · 认不得 · 这台系统也读不出）⇒ `UTC`（分时段此刻就是按它算的，设成它只是把默认写明）。
#[test]
fn the_unknown_zone_hint_always_names_a_zone() {
    let home = Home::new("view-hint-tz");
    let ctx = home.ctx();
    home.saw(&ctx, S1);
    let tz_hint = |tz: &crate::common::time::Tz| {
        session_view_in(&ctx, &home, S1, tz)
            .hints
            .into_iter()
            .find(|h| matches!(h.hint, RotHint::TzUnknown { .. }))
            .expect("时区不明那一条")
    };
    let named = tz_hint(&crate::common::time::Tz::named("Europe/Paris").expect("tz"));
    assert_eq!(
        named.hint,
        RotHint::TzUnknown {
            zone: "Europe/Paris".into()
        }
    );
    assert_eq!(named.text, copy_core::copy_text("beRotation.hint.tz", &[]));
    for unsaid in [None, Some("Mars/Base")] {
        let n = tz_hint(&crate::common::time::Tz::of(unsaid));
        assert_eq!(
            n.hint,
            RotHint::TzUnknown { zone: "UTC".into() },
            "{unsaid:?}：说不出 ⇒ 照算的那一个"
        );
        assert_eq!(n.text, copy_core::copy_text("beRotation.hint.tz", &[]));
    }
    let here =
        tz_hint(&crate::common::time::Tz::named(crate::common::time::TZ_HERE).expect("local"));
    assert_eq!(
        here.hint,
        RotHint::TzUnknown {
            zone: crate::common::time::Tz::here().iana_name()
        },
        "「这一台」⇒ 这台系统的时区名"
    );
}

/// ★ 提示带上按钮要的东西：出错 ⇒ 那份文件的路径；时区不明 ⇒ 看的那一台的时区名；旧格式 ⇒ 哪几份、在哪。
/// 时刻的字照看的那一台的时区写。
#[test]
fn the_hints_carry_what_their_buttons_need() {
    let home = Home::new("view-hint-acts");
    let ctx = home.ctx();
    home.saw(&ctx, S1);
    std::fs::create_dir_all(home.root.join("strategies/v3")).expect("mkdir");
    std::fs::write(
        home.root.join("strategies/v3/old-one.rhai"),
        "fn score() {}",
    )
    .expect("w");
    let tz = crate::common::time::Tz::iana("Asia/Shanghai").expect("tz");
    let v = session_view_in(&ctx, &home, S1, &tz);
    assert_eq!(
        v.now_text,
        crate::common::time::hm(tz.local(i64::try_from(v.now).expect("i64"))),
        "此刻的字按看的那一台的时区"
    );
    assert!(
        v.hints.iter().any(|h| h.hint
            == RotHint::TzUnknown {
                zone: "Asia/Shanghai".into()
            }),
        "{:?}",
        v.hints
    );
    let old = v.hints.iter().find_map(|h| match &h.hint {
        RotHint::OldScripts { n, files } => Some((*n, files.clone())),
        _ => None,
    });
    let (n, files) = old.expect("旧格式那一条");
    assert!(
        v.hints
            .iter()
            .filter(|h| matches!(
                h.hint,
                RotHint::TzUnknown { .. } | RotHint::OldScripts { .. }
            ))
            .all(|h| h.tone == Tone::Need),
        "要人动手的那两种是「需手动」：{:?}",
        v.hints
    );
    assert_eq!(n, 1);
    assert_eq!(files[0].name, "old-one.rhai");
    assert!(
        files[0].path.ends_with("old-one.rhai") && files[0].path.contains("v3"),
        "{:?}",
        files
    );

    std::fs::write(
        home.root.join("strategies/broken.rhai"),
        "/*--- rotation\n{\"format\": 5}\n---*/\n",
    )
    .expect("w");
    home.copy_of(&ctx, S1, |c| {
        c.code = "fn decide(ctx) { throw \"x\"; }".into();
        c.rev = "h:x".into();
    });
    let v = session_view(&ctx, &home, S1);
    let err = v
        .hints
        .iter()
        .find(|h| matches!(h.hint, RotHint::StrategyError { .. }))
        .expect("出错那一条");
    // 后端给齐的那张表：［看代码］带着文件的路径、字写好；不是旧的 ctx 写法 ⇒ 没有［照编辑器重写］。
    let path = err
        .acts
        .iter()
        .find_map(|a| match &a.does {
            cmd_wire::accounts::rotation::RotHintDo::Code { path } => {
                assert_eq!(a.label, copy_core::copy_text("rot.hint.code", &[]));
                Some(path.clone())
            }
            cmd_wire::accounts::rotation::RotHintDo::Rewrite => None,
        })
        .expect("带着文件的路径");
    assert_eq!(err.acts.len(), 1, "{:?}", err.acts);
    assert!(
        path.ends_with("by-list.rhai") && path.contains("strategies"),
        "{path}"
    );
}

/// ★ 策略出错那一句照文案表：第几行（文件里的）· 哪一种（说法，不是 Rhai 的原话）· 改按默认优先级；原话进复制详情。
#[test]
fn a_strategy_error_is_said_in_words_with_its_line_and_the_raw_text_as_detail() {
    let home = Home::new("view-error-words");
    let ctx = home.ctx();
    home.saw(&ctx, S1);
    shelf::write_file(
        &home.own(),
        "div",
        "// 说明\n/*--- rotation\n{\"format\": 5, \"settings\": {\"accounts\": [{\"start\": true}]}}\n---*/\nfn decide(ctx) {\n  let x = 1 / 0;\n  #{ order: [] }\n}\n",
    )
    .expect("写策略");
    home.load(&ctx, S1, Some("div"));
    let v = session_view(&ctx, &home, S1);
    let n = v
        .hints
        .iter()
        .find(|h| matches!(h.hint, RotHint::StrategyError { .. }))
        .unwrap_or_else(|| panic!("出错那一条：{:?}", v.hints));
    let why = copy_core::copy_text("beRotation.why.divZero", &[]);
    assert_eq!(
        n.text,
        copy_core::copy_text(
            "beRotation.hint.errorLine",
            &[("name", "div"), ("line", "6"), ("why", &why)]
        ),
        "第 6 行（说明 1 行 ＋ 头 3 行 ＋ fn 那 1 行）"
    );
    assert!(!n.text.contains("Division"), "上屏不带原话：{}", n.text);
    let detail = n.detail.as_deref().expect("带复制详情");
    assert!(detail.contains("Division by zero"), "{detail}");

    // 别的提示没有复制详情。
    assert!(v
        .hints
        .iter()
        .filter(|h| !matches!(h.hint, RotHint::StrategyError { .. }))
        .all(|h| h.detail.is_none()));
}

/// ★ 会话用自己的副本：文件改过（存成新版）⇒ 会话照旧照它载入的那一版判，出「策略改过了 · 载入新版」；设置页出「N 个会话还在用旧版」。
/// 载入新版（下拉选同一份）⇒ 提示没了、照新的判；「都载入新版」⇒ 在用旧版的活会话都换上。
#[test]
fn a_session_keeps_its_copy_until_it_loads_the_new_version() {
    let home = Home::new("view-newer");
    let ctx = home.ctx();
    home.saw(&ctx, S1);
    home.saw(&ctx, S2);
    let newer = |v: &RotationViewReply| v.hints.iter().any(|h| h.hint == RotHint::Newer);
    let page = || {
        view_with(
            &ctx,
            &RotationViewReq {
                target: RotTarget::Strategy {
                    strategy: "by-list".into(),
                },
                hours: None,
                limit: None,
                saw_changed: None,
            },
            now(),
            &crate::common::time::Tz::default(),
            &home.alive(),
        )
        .expect("ok")
    };
    let older = |v: &RotationViewReply| {
        v.hints.iter().find_map(|h| match h.hint {
            RotHint::Older { n } => Some((n, h.text.clone())),
            _ => None,
        })
    };
    assert!(!newer(&session_view(&ctx, &home, S1)) && older(&page()).is_none());
    let before = session_view(&ctx, &home, S1).listed;
    home.settings_of(
        "by-list",
        json!({"caps": {}, "capKind": "hard", "accounts": [{"start": true}, {"id": "b"}]}),
    );
    let v = session_view(&ctx, &home, S1);
    assert!(newer(&v), "{:?}", v.hints);
    assert!(v
        .hints
        .iter()
        .any(|h| h.hint == RotHint::Newer && h.text.contains("by-list")));
    assert_eq!(v.listed, before, "文件改了，会话照旧照它的副本");
    assert!(
        newer(&pool_view(&ctx, &home)),
        "池子那一形（设置页那张卡）也带「载入新版」那一条"
    );
    assert!(
        pool_view(&ctx, &home)
            .hints
            .iter()
            .all(|h| matches!(h.hint, RotHint::Newer | RotHint::BookUnreadable { .. })),
        "池子那一形只交设置页别处不说的那几条，界面照摆"
    );
    let (n, text) = older(&page()).expect("设置页那一条");
    assert_eq!(n, 2);
    assert!(text.contains('2'), "{text}");

    home.load(&ctx, S1, Some("by-list"));
    let v = session_view(&ctx, &home, S1);
    assert!(
        !newer(&v) && v.listed == 2,
        "载入新版以后照新的：{:?}",
        v.hints
    );
    assert_eq!(
        older(&page()).map(|x| x.0),
        None,
        "这台只载入一份：载入新版以后池里都照新的"
    );
    assert!(older(&page()).is_none() && !newer(&session_view(&ctx, &home, S2)));
    assert!(!newer(&pool_view(&ctx, &home)));
}

// ── quota-read ────────────────────────────────────────────────────────────────

/// ★ `quota-read`：每条加显示态（「快满」按固定的 80%：线是策略的设置，后端说不出「到线」）；没出过数的号另列；
/// 应答里零令牌、零账号身份原值。
#[test]
fn quota_read_adds_the_display_state() {
    let home = Home::new("quota");
    let ctx = home.ctx();
    seen(&ctx, "a", 0.5, None);
    seen(&ctx, "b", 0.86, None);
    seen(&ctx, "api", 0.0, Some(now() + 600));
    let got = serde_json::to_value(quota_read_with(
        &ctx,
        now(),
        &crate::common::time::Tz::default(),
    ))
    .expect("json");
    let row = |acct: &str| {
        got["accounts"]
            .as_array()
            .expect("accounts")
            .iter()
            .find(|r| r["account"] == acct)
            .cloned()
            .expect("row")
    };
    assert_eq!(row("a")["state"], "ok");
    assert_eq!(row("b")["state"], "near");
    assert_eq!(row("api")["state"], "refused");
    assert_eq!(got["unseen"][0]["account"], "c");
    let text = got.to_string();
    for secret in [UUID_B, B_TOKEN, B_REFRESH] {
        assert!(!text.contains(secret), "{secret} 漏进了应答");
    }
    assert!(!text.contains("atLine"), "「到线」那一格该删了");
}

/// ★ `quota-read` 的 `candidates`：出过数的在前、没出过的在后；`_`（起会话时没说是哪个号）出过数也不在里面。
#[test]
fn quota_read_hands_over_the_candidates_without_the_unnamed_account() {
    let home = Home::new("cands");
    let ctx = home.ctx();
    seen(&ctx, "_", 0.1, None);
    seen(&ctx, "a", 0.5, None);
    seen(&ctx, "api", 0.0, None);
    let got = serde_json::to_value(quota_read_with(
        &ctx,
        now(),
        &crate::common::time::Tz::default(),
    ))
    .expect("json");
    let cands = got["candidates"].as_array().expect("candidates");
    let ids: Vec<&str> = cands
        .iter()
        .map(|c| c["account"].as_str().unwrap_or(""))
        .collect();
    assert_eq!(ids, ["a", "api", "b", "c"], "{got}");
}

/// ★ 设置那几格照声明解好再出（两端照画，不各自解继承）：号那一行设成空的那一项（`null`）算自己设的；号没设、声明说跟总体 ⇒ 总体的值、`all`；
/// 24 小时条每窗一格、段带字；策略字挑好、窗那一格的标签拼好；号那一行带写好的头一行与悬停那一句。
#[test]
fn the_board_carries_each_cell_resolved_once() {
    let home = Home::new("board");
    let ctx = home.ctx();
    seen(&ctx, "b", 0.4, None);
    home.settings_of("by-reset", json!({"force": null, "capKind": "hard", "caps": {"5h": [{"from": 0, "to": 600, "v": 0}, {"from": 600, "to": 1440, "v": 80}]},
                       "accounts": [{"start": true, "stint": null}, {"id": "b", "capKind": "soft"}]}));
    let v = view_with(
        &ctx,
        &RotationViewReq {
            target: RotTarget::Strategy {
                strategy: "by-reset".into(),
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
    let pick = |cells: &[RotCell], key: &str, w: Option<&str>| -> RotCell {
        cells
            .iter()
            .find(|c| c.key == key && c.window.as_deref() == w)
            .cloned()
            .unwrap_or_else(|| panic!("{key}"))
    };
    let force = pick(&v.board.all, "force", None);
    assert_eq!(
        (force.v.clone(), force.from),
        (Value::Null, form::RotFrom::Own)
    );
    assert_eq!(force.label.0, "强制切换阈值");
    assert_eq!(force.nullable.as_deref(), Some("不强制切换"));
    assert_eq!(
        force.num,
        Some(0.0),
        "空的那一项：框里写声明默认 · 下限 · 0 里头一个是数的"
    );
    assert_eq!(v.board.rows.len(), v.listed);
    let (r0, r1) = (&v.board.rows[0].cells, &v.board.rows[1].cells);
    assert_eq!(v.board.rows[1].account, "b");
    // 读数里只有 5 小时那一窗 ⇒ 那一句只写那一窗（收到几窗写几截）。
    assert!(
        v.board.rows[1].line.starts_with("5h 40%") && !v.board.rows[1].line.contains("7d"),
        "{}",
        v.board.rows[1].line
    );
    assert!(
        v.board.rows[1].hover.contains("40%"),
        "{}",
        v.board.rows[1].hover
    );
    let stint0 = pick(r0, "stint", None);
    assert_eq!((stint0.v, stint0.from), (Value::Null, form::RotFrom::Own));
    assert_eq!(pick(r1, "stint", None).from, form::RotFrom::Default);
    let kind0 = pick(r0, "capKind", None);
    assert_eq!((kind0.v, kind0.from), (json!("hard"), form::RotFrom::All));
    assert_eq!(pick(r1, "capKind", None).from, form::RotFrom::Own);
    assert!(!kind0.choices.is_empty() && kind0.choices.iter().all(|c| !c.label.is_empty()));
    let caps = pick(r0, "caps", Some("5h"));
    assert_eq!(caps.from, form::RotFrom::All);
    assert_eq!(caps.label.0, "用量上限 · 5h");
    let zero = copy_core::copy_text("rot.day.zero", &[]);
    assert_eq!(
        caps.segs
            .iter()
            .map(|s| (s.from, s.to, s.text.0.as_str(), s.tip.0.as_str()))
            .collect::<Vec<_>>(),
        [
            (0, 600, zero.as_str(), "00:00–10:00 · 上限 0%"),
            (600, 1440, "80%", "10:00–24:00 · 上限 80%")
        ]
    );
    assert_eq!(
        caps.segs
            .iter()
            .map(|s| (s.from_text.0.as_str(), s.to_text.0.as_str()))
            .collect::<Vec<_>>(),
        [("00:00", "10:00"), ("10:00", "24:00")],
        "一段一行那两格的钟点后端写好"
    );
    assert_eq!(
        pick(r0, "caps", Some("7d")).segs.len(),
        1,
        "没设 ⇒ 声明默认那一整段"
    );
    // 会话里只看的规则摘要：一格一句，名字 · 此刻的值（选项名 · 每段那一句 · 可空的说法）都是这里写好的。
    let sep = copy_core::copy_text("kit.text.sep", &[]);
    let rules = &v.board.rows[0].rules;
    assert_eq!(rules.len(), r0.len());
    let kind = kind0.choices.iter().find(|c| c.v == "hard").expect("hard");
    assert!(
        rules.contains(&format!("{}{sep}{}", kind0.label.0, kind.label)),
        "{rules:?}"
    );
    assert!(
        rules.contains(&format!(
            "用量上限 · 5h{sep}00:00–10:00 · 上限 0%{sep}10:00–24:00 · 上限 80%"
        )),
        "{rules:?}"
    );
    let stint = pick(r0, "stint", None);
    assert!(
        rules.contains(&format!(
            "{}{sep}{}",
            stint.label.0,
            stint.nullable.expect("可空")
        )),
        "{rules:?}"
    );
}

/// ★ 编辑器那一份画出来：只回此刻该出的格（延迟 · 切出条件跟着切入 · 切出），挂着的格带它挂在哪；7 天没另设 ⇒ 同 5 小时、带那颗按钮的字；
/// 号名旁的记号照每号取的那一项（强制切入 ↺ · 延迟切入虚线框 · 强制切出 ⇥），悬停「切入 · 强制切入」；前面那半句照声明。
#[test]
fn the_editor_board_shows_cells_by_their_conditions_and_marks_by_the_choice() {
    let home = Home::new("editor-board");
    let ctx = home.ctx();
    shelf::write_file(
        &home.own(),
        "ed",
        &setup::editor::fresh(&["a".into(), "b".into(), "c".into()], Some("UTC".into())),
    )
    .expect("写");
    home.settings_of(
        "ed",
        json!({"smart": true, "accounts": [{"id": "a", "in": "force"}, {"id": "b", "in": "delay", "out": "force", "outTotal": null}, {"id": "c"}]}),
    );
    let v = view_with(
        &ctx,
        &RotationViewReq {
            target: RotTarget::Strategy {
                strategy: "ed".into(),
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
    let keys = |i: usize| -> Vec<(String, Option<String>)> {
        v.board.rows[i]
            .cells
            .iter()
            .map(|c| (c.key.clone(), c.window.clone()))
            .collect()
    };
    let k = |key: &str, w: Option<&str>| (key.to_string(), w.map(str::to_string));
    assert_eq!(
        keys(0),
        [
            k("caps", Some("5h")),
            k("caps", Some("7d")),
            k("caps", Some("30d")),
            k("in", None),
            k("out", None)
        ]
    );
    assert_eq!(
        keys(1),
        [
            k("caps", Some("5h")),
            k("caps", Some("7d")),
            k("caps", Some("30d")),
            k("in", None),
            k("wait", None),
            k("out", None),
            k("outTotal", None)
        ]
    );
    let row1 = &v.board.rows[1].cells;
    let wait = row1.iter().find(|c| c.key == "wait").expect("延迟");
    assert_eq!(wait.under.as_deref(), Some("in"));
    let total = row1.iter().find(|c| c.key == "outTotal").expect("切出条件");
    assert_eq!(
        (total.lead.as_deref(), total.nullable.as_deref(), &total.v),
        (Some("其余号余量合计达到"), Some("一有额度"), &Value::Null)
    );
    let w7 = &row1[1];
    assert_eq!(
        (w7.from, w7.same.as_deref()),
        (form::RotFrom::Same, Some("同 5h"))
    );
    assert_eq!(row1[0].same, None, "第一窗没有那颗按钮");
    assert_eq!(
        row1[0]
            .segs
            .iter()
            .map(|g| (g.from, g.to, g.v))
            .collect::<Vec<_>>(),
        [(0, 1440, 90.0)],
        "没设 ⇒ 声明默认那一整段"
    );
    let marks = |i: usize| -> Vec<(Option<String>, bool, String)> {
        v.board.rows[i]
            .marks
            .iter()
            .map(|m| (m.glyph.clone(), m.dashed, m.tip.clone()))
            .collect()
    };
    assert_eq!(
        marks(0),
        [(Some("↺".into()), false, "切入 · 强制切入".into())]
    );
    assert_eq!(
        marks(1),
        [
            (None, true, "切入 · 延迟切入".into()),
            (Some("⇥".into()), false, "切出 · 强制切出".into())
        ]
    );
    assert_eq!(marks(2), []);
    assert_eq!(
        v.board.rows[1].rules.len(),
        row1.len(),
        "摘要只写出来的那几格"
    );
    assert_eq!(
        v.board
            .all
            .iter()
            .map(|c| c.key.as_str())
            .collect::<Vec<_>>(),
        ["smart"]
    );
    assert!(!v.strategy.as_ref().expect("那一份").hand);
}

/// ★ 号列表里有这台账号库没有的号（kun）⇒ 设置行照号列表逐个出、各带它在列表里的真行号：c 那一行画的是 c 的设置（不是 kun 的）；
/// kun 照实出一行、头一句写「账号库里无此号」；不在策略里的号（b）不出设置格；`accounts` 前 `listed` 个与设置行一一对应。
#[test]
fn a_listed_account_missing_here_keeps_every_row_on_its_own_settings() {
    let home = Home::new("missing-row");
    let ctx = home.ctx();
    shelf::write_file(
        &home.own(),
        "ed",
        &setup::editor::fresh(&["a".into(), "b".into(), "c".into()], Some("UTC".into())),
    )
    .expect("写");
    home.settings_of(
        "ed",
        json!({"accounts": [{"id": "a"}, {"id": "kun", "in": "delay"}, {"id": "c", "in": "force"}]}),
    );
    let v = strategy_view(&ctx, &home, "ed");
    assert_eq!(
        v.board
            .rows
            .iter()
            .map(|r| (r.account.as_str(), r.row))
            .collect::<Vec<_>>(),
        [("a", 0), ("kun", 1), ("c", 2)],
        "一个列表里的号一行、带它在列表里的行号；不在列表里的号不出设置格"
    );
    assert_eq!(v.listed, 3);
    assert_eq!(
        v.accounts[..v.listed]
            .iter()
            .map(|a| a.fact.account.as_str())
            .collect::<Vec<_>>(),
        ["a", "kun", "c"]
    );
    let glyphs = |i: usize| -> Vec<Option<String>> {
        v.board.rows[i]
            .marks
            .iter()
            .map(|m| m.glyph.clone())
            .collect()
    };
    assert_eq!(
        glyphs(2),
        [Some("↺".to_string())],
        "c 那一行照 c 的强制切入画"
    );
    assert!(
        v.board.rows[1].marks.iter().any(|m| m.dashed),
        "kun 那一行照 kun 的延迟切入画"
    );
    assert_eq!(
        v.board.rows[1].line,
        copy_core::copy_text("rot.acct.missing", &[])
    );
    assert_eq!(
        v.board.rows.iter().map(|r| r.missing).collect::<Vec<_>>(),
        [false, true, false],
        "库里没有的那一行带成品信号（界面照它出「清掉库里没有的号」，不比字）"
    );
}

/// ★ 号列表 `[a, gone, b]`、账号库 `[a, b, c, api]`（两头各缺一个）：看板逐行号名照它自己在列表里的 id，库里没有的 gone 照实出一行，
/// 库里有、列表里没有的 c · api 不进设置格；对第三行设一格 ⇒ 落在 b 那一行（文件里与看板上都是），gone 那一行不沾。
#[test]
fn every_board_row_names_its_own_listed_account_and_edits_land_on_it() {
    let home = Home::new("gap-both");
    let ctx = home.ctx();
    home.settings_of(
        "by-list",
        json!({"accounts": [{"id": "a"}, {"id": "gone"}, {"id": "b"}]}),
    );
    let rows = |v: &RotationViewReply| -> Vec<(String, usize)> {
        v.board
            .rows
            .iter()
            .map(|r| (r.account.clone(), r.row))
            .collect()
    };
    let v = strategy_view(&ctx, &home, "by-list");
    assert_eq!(
        rows(&v),
        [("a".to_string(), 0), ("gone".into(), 1), ("b".into(), 2)]
    );
    assert_eq!(
        v.accounts[..v.listed]
            .iter()
            .map(|a| a.fact.account.as_str())
            .collect::<Vec<_>>(),
        ["a", "gone", "b"]
    );
    let rev = shelf::all(ctx.setup.dir().as_deref())
        .iter()
        .find(|s| s.id == "by-list")
        .expect("那一份")
        .rev
        .clone();
    crate::faces::accounts::rotation::rotation_edit_face::settings_with(
        &ctx,
        &home.own(),
        &crate::faces::accounts::rotation::rotation_edit_face::RotationSettingsReq {
            strategy: "by-list".into(),
            edit: crate::faces::accounts::rotation::rotation_edit_face::RotEdit::Set {
                key: "delay".into(),
                row: Some(v.board.rows[2].row),
                v: json!(30),
            },
            if_rev: rev,
        },
    )
    .expect("设得上");
    let src =
        std::fs::read_to_string(home.root.join(shelf::DIR_NAME).join("by-list.rhai")).expect("读");
    assert_eq!(
        backend_accounts::rotation::setup::script::parse(&src)
            .expect("读得懂")
            .head
            .settings["accounts"],
        json!([{"id": "a"}, {"id": "gone"}, {"id": "b", "delay": 30}])
    );
    let v = strategy_view(&ctx, &home, "by-list");
    let delay = |i: usize| {
        v.board.rows[i]
            .cells
            .iter()
            .find(|c| c.key == "delay")
            .cloned()
            .expect("delay")
    };
    assert_eq!(v.board.rows[2].account, "b");
    assert_eq!((delay(2).v, delay(2).from), (json!(30), form::RotFrom::Own));
    assert_ne!(delay(1).from, form::RotFrom::Own, "gone 那一行不沾");
}

/// ★ 中转账本里没有的会话：上游是自设的 ⇒ 照实写额度看不到 · 换号不适用（手机照抄这一句）；不是 ⇒ 照旧「后端未见过该会话」。码都是 `no_session`。
#[test]
fn an_unseen_session_with_its_own_upstream_says_so() {
    let said = |own: bool| match session_gone(own) {
        RotationViewErr::NoSession(s) => s,
        _ => panic!("不是 no_session"),
    };
    assert_eq!(
        said(true),
        copy_core::copy_text("acct.own.line", &[]).into()
    );
    assert_eq!(
        said(false),
        copy_core::copy_text("beRotation.session.gone", &[]).into()
    );
}

/// ★ 一格出不出［恢复默认］后端算一次（`reset`，两端照它）：自己设的那一格出；跟总体 · 声明默认的不出；
/// 分段后面那几窗另设的不出（它们照［同第一窗］回去），分段第一窗自己设的照出。
#[test]
fn the_board_says_which_cells_can_go_back_to_default() {
    let home = Home::new("reset-cells");
    let ctx = home.ctx();
    shelf::write_file(
        &home.own(),
        "ed",
        &setup::editor::fresh(&["a".into(), "b".into()], Some("UTC".into())),
    )
    .expect("写");
    let segs = json!([{"from": 0, "to": 1440, "v": 70}]);
    home.settings_of(
        "ed",
        json!({"smart": true, "accounts": [{"id": "a"}, {"id": "b", "in": "force", "caps": {"5h": segs, "7d": segs}}]}),
    );
    let v = strategy_view(&ctx, &home, "ed");
    let at = |i: usize, key: &str, w: Option<&str>| -> (form::RotFrom, bool) {
        let c = v.board.rows[i]
            .cells
            .iter()
            .find(|c| c.key == key && c.window.as_deref() == w)
            .unwrap_or_else(|| panic!("{key}"));
        (c.from, c.reset)
    };
    assert_eq!(at(1, "in", None), (form::RotFrom::Own, true));
    assert_eq!(at(1, "caps", Some("5h")), (form::RotFrom::Own, true));
    assert_eq!(
        at(1, "caps", Some("7d")),
        (form::RotFrom::Own, false),
        "分段后面那几窗另设的照［同第一窗］回去，不出［恢复默认］"
    );
    assert!(!at(0, "in", None).1, "没设的那一格不出");
    assert!(!at(0, "caps", Some("5h")).1);
    let smart = v
        .board
        .all
        .iter()
        .find(|c| c.key == "smart")
        .expect("smart");
    assert_eq!((smart.from, smart.reset), (form::RotFrom::Own, true));
}

/// 换号记录那一行「从哪个号 → 到哪个号」由后端照号名写好（界面照抄，不拿号表自己拼）。
#[test]
fn a_log_row_carries_its_move_line() {
    let rows = log_rows(
        crate::agents::fake::AGENT_KIND,
        &[book::Log {
            at: 1,
            from: "work".into(),
            to: "home".into(),
            cause: book::Cause::Order,
            why: None,
            saw: None,
        }],
    );
    let account_text = |a: &str| {
        backend_accounts::quota::name_words::account_text_of(crate::agents::fake::AGENT_KIND, a)
    };
    assert_eq!(
        rows[0].moved,
        copy_core::copy_text(
            "rot.strip.move",
            &[
                ("from", &account_text("work")),
                ("to", &account_text("home"))
            ]
        )
    );
}

/// 号牌与换号记录的号名照那条会话那一家问：账号 0 叫那一家默认家目录的短形：默认那一家有本机布局、写得出短形，替身家不在注册表里、说不出 ⇒ 空串；两家叫法不同，传错家就对不上。
#[test]
fn plates_and_log_rows_name_account_zero_after_the_sessions_family() {
    use backend_accounts::quota::name_words::account_text_of;
    let (default, fake) = (
        crate::agents::default_kind(),
        crate::agents::fake::AGENT_KIND,
    );
    assert_ne!(
        account_text_of(default, "0"),
        account_text_of(fake, "0"),
        "两家账号 0 的叫法一样 ⇒ 下面几条分不出是不是照家问的"
    );
    let colors = std::collections::BTreeMap::new();
    let log = [book::Log {
        at: 1,
        from: "0".into(),
        to: "work".into(),
        cause: book::Cause::Order,
        why: None,
        saw: None,
    }];
    for agent in [default, fake] {
        assert_eq!(
            plate_of(agent, "0", &colors).label.0,
            account_text_of(agent, "0")
        );
        assert_eq!(
            log_rows(agent, &log)[0].moved,
            copy_core::copy_text(
                "rot.strip.move",
                &[("from", &account_text_of(agent, "0")), ("to", "work")]
            )
        );
    }
}

/// ★ 会话那一形带 `seat`：分到的号就是池子这一判给它的（同 `decision.pick`）；同池别的几条各在哪个号（不含它自己，号同它们各自那一形）。
#[test]
fn a_session_view_says_where_it_sits_and_where_its_mates_are() {
    let home = Home::new("seat");
    let ctx = home.ctx();
    home.saw(&ctx, S1);
    home.saw(&ctx, S2);
    seen(&ctx, "a", 0.4, None);
    let v = session_view(&ctx, &home, S1);
    let seat = v.seat.as_ref().expect("在池里");
    assert_eq!(
        seat.account.as_deref(),
        v.decision.as_ref().and_then(|d| d.pick.as_deref())
    );
    assert_eq!(
        seat.mates
            .iter()
            .map(|m| m.sid.as_str())
            .collect::<Vec<_>>(),
        [S2]
    );
    let s2 = session_view(&ctx, &home, S2);
    assert_eq!(
        seat.mates[0].account,
        s2.seat.as_ref().and_then(|s| s.account.clone()),
        "同一判"
    );
    assert_eq!(seat.mates[0].title, S2[..8], "叫什么同会话那一形的标题");
    assert!(v.pool.is_empty(), "会话那一形不出池子那几行");
}

/// ★ 会话那一形带 `join`：此刻那一格 ＋ 选项（不轮换 · 本机池 · 目录里每一份各一个「自己一份」；字都是后端写的，读不懂的那份灰着）。
/// 自己一份那条照它载入的那份判、同池没有别人，本机池那条的同池里也没有它；那份文件在它载入之后改过 ⇒ 它那一形带 `Newer`，本机池不带。
#[test]
fn a_session_on_its_own_copy_sits_alone_and_says_so() {
    use crate::faces::accounts::rotation::rotation_edit_face::{join_with, RotationJoinReq};
    use cmd_wire::accounts::rotation::RotJoin;
    let home = Home::new("own-seat");
    let ctx = home.ctx();
    home.saw(&ctx, S1);
    home.saw(&ctx, S2);
    shelf::write_file(&home.own(), "broken", "fn decide(").expect("写");
    join_with(
        &ctx,
        &home.own(),
        &RotationJoinReq {
            sid: S2.into(),
            pool: Some(RotJoin::Own("by-reset".into())),
        },
    )
    .expect("自己一份");
    let v1 = session_view(&ctx, &home, S1);
    assert!(
        v1.seat.as_ref().expect("在本机池").mates.is_empty(),
        "单人池那条不在本机池的同池里"
    );
    let row = v1.join.as_ref().expect("会话那一形带 join");
    assert_eq!(row.value, Some(RotJoin::Machine));
    let values: Vec<Option<RotJoin>> = row.choices.iter().map(|c| c.value.clone()).collect();
    assert_eq!(
        values,
        [
            None,
            Some(RotJoin::Machine),
            Some(RotJoin::Own("broken".into())),
            Some(RotJoin::Own("by-list".into())),
            Some(RotJoin::Own("by-reset".into())),
            Some(RotJoin::Own("third".into())),
        ]
    );
    assert_eq!(
        row.choices[0].label,
        copy_core::copy_text("rot.none.label", &[])
    );
    assert_eq!(
        row.choices[4].shown,
        copy_core::copy_text("beRotation.join.own", &[("name", "by-reset")])
    );
    assert!(
        !row.choices[2].enabled && row.choices[2].why.is_some(),
        "读不懂的那份灰着"
    );
    let heads: Vec<Option<String>> = row.choices.iter().map(|c| c.head.clone()).collect();
    assert_eq!(
        heads,
        [
            None,
            None,
            Some(copy_core::copy_text("rot.join.own", &[])),
            None,
            None,
            None,
        ],
        "组名只带在「自己一份」那一组的头一项上"
    );
    assert!(row
        .choices
        .iter()
        .filter(|c| c.value.is_some())
        .all(|c| c.value == Some(RotJoin::Own("broken".into())) || c.enabled));
    let v2 = session_view(&ctx, &home, S2);
    assert_eq!(
        v2.join.as_ref().and_then(|j| j.value.clone()),
        Some(RotJoin::Own("by-reset".into()))
    );
    assert_eq!(
        v2.strategy.as_ref().map(|s| s.id.as_str()),
        Some("by-reset")
    );
    assert!(v2.seat.as_ref().expect("单人池").mates.is_empty());
    let newer = |v: &RotationViewReply| v.hints.iter().any(|h| h.hint == RotHint::Newer);
    assert!(!newer(&v2));
    home.settings_of(
        "by-reset",
        json!({"caps": {}, "capKind": "hard", "accounts": [{"start": true}, {"id": "b"}]}),
    );
    assert!(newer(&session_view(&ctx, &home, S2)), "它载入的那份改过了");
    assert!(!newer(&session_view(&ctx, &home, S1)), "本机池那份没改");
}

/// 池子那一形（不写家 ⇒ 这台缺省那一家，claude-code）。
fn pool_view(ctx: &Ctx, home: &Home) -> RotationViewReply {
    view_with(
        ctx,
        &RotationViewReq {
            target: RotTarget::Pool { pool: None },
            hours: None,
            limit: None,
            saw_changed: None,
        },
        now(),
        &crate::common::time::Tz::default(),
        &home.alive(),
    )
    .expect("读得到")
}

/// ★ 池子那一形：每号一行（行数同 `accounts`，号同序）；两条会话各落在它分到的那一行；几点重置照证据写成钟面；
/// 这台不轮换 ⇒ 没有行、没有策略。
#[test]
fn a_pool_view_has_one_row_per_account_with_its_sessions() {
    let home = Home::new("pool");
    let ctx = home.ctx();
    home.saw(&ctx, S1);
    home.saw(&ctx, S2);
    seen(&ctx, "a", 0.4, None);
    let v = pool_view(&ctx, &home);
    assert_eq!(v.strategy.as_ref().map(|s| s.id.as_str()), Some("by-list"));
    assert_eq!(
        v.title.as_deref(),
        Some(
            copy_core::copy_text(
                "beRotation.pool.head",
                &[
                    (
                        "family",
                        &crate::agents::family_said_among(
                            crate::agents::REGISTRY,
                            crate::agents::claudecode::AGENT_KIND,
                        ),
                    ),
                    ("n", "2"),
                ],
            )
            .as_str()
        ),
        "卡头：哪一家 · 池里几条会话（后端写）"
    );
    assert_eq!(
        v.pool
            .iter()
            .map(|r| r.account.as_str())
            .collect::<Vec<_>>(),
        v.accounts
            .iter()
            .map(|a| a.fact.account.as_str())
            .collect::<Vec<_>>()
    );
    let mut sids: Vec<&str> = v
        .pool
        .iter()
        .flat_map(|r| r.sessions.iter().map(|m| m.sid.as_str()))
        .collect();
    sids.sort_unstable();
    assert_eq!(sids, [S1, S2]);
    for r in &v.pool {
        for m in &r.sessions {
            assert_eq!(m.account.as_deref(), Some(r.account.as_str()));
        }
    }
    let a = v.pool.iter().find(|r| r.account == "a").expect("a 那一行");
    assert_eq!(a.resets_at, "04:00", "一小时后重置");
    // 两格缺的时候也是后端写好的字（界面不判空）：说不出几点重置 ⇒「说不清」；几点满只有三种说法。
    let fulls = [
        copy_core::copy_text("beRotation.pool.notFull", &[]),
        copy_core::copy_text("beRotation.pool.fullNow", &[]),
    ];
    let at_tail = copy_core::copy_text("beRotation.pool.fullAt", &[("at", "")]);
    for r in &v.pool {
        assert!(!r.resets_at.is_empty(), "{}", r.account);
        assert!(
            fulls.contains(&r.full_at) || r.full_at.ends_with(at_tail.trim()),
            "{}",
            r.full_at
        );
    }
    let quiet = v
        .pool
        .iter()
        .find(|r| r.account == "c")
        .expect("c 那一行（没读数）");
    assert_eq!(
        quiet.resets_at,
        copy_core::copy_text("beRotation.reason.unknown", &[])
    );
    assert!(v.seat.is_none());
    crate::faces::accounts::rotation::rotation_edit_face::plan_with(
        &ctx,
        &home.own(),
        &crate::faces::accounts::rotation::rotation_edit_face::RotationPlanReq { strategy: None },
    )
    .expect("不轮换");
    let off = pool_view(&ctx, &home);
    assert!(off.pool.is_empty() && off.strategy.is_none());
}

/// 理由那一句照码挑文案表里的一句（`why_line`），数写成「约 160 万」那样；没有一句是 JSON。
fn why_of(at: Option<&str>, r: serde_json::Value) -> String {
    crate::faces::accounts::rotation::rotation_try_face::why_line(
        crate::agents::fake::AGENT_KIND,
        at,
        &r,
    )
}

/// ★ 留下没过门槛那一句：「留在 j：换到 r 要重写约 160 万，少卡约 0……」，字出自文案表；每个码都写成一句、不漏 JSON。
#[test]
fn a_reason_is_one_sentence_from_the_copy_table() {
    let account_text = |a: &str| {
        backend_accounts::quota::name_words::account_text_of(crate::agents::fake::AGENT_KIND, a)
    };
    let cost = |stuck: f64, rewrite: f64| json!({"stuck": stuck, "rewrite": rewrite, "weekly": 0.0, "expire": 0.0});
    let under = why_of(
        Some("j"),
        json!({"code": "under_bar", "to": "r", "gain": -1_600_000.0, "se": 300_000.0, "k": 2.0,
               "stay": cost(0.0, 0.0), "move": cost(0.0, 1_600_000.0)}),
    );
    assert_eq!(
        under,
        copy_core::copy_text(
            "beRotation.reason.underBar",
            &[
                ("account", &account_text("j")),
                ("to", &account_text("r")),
                ("rewrite", "160 万"),
                ("stuck", "0"),
                ("gain", "-160 万"),
                ("bar", "60 万"),
            ]
        )
    );
    let cases = [
        json!({"code": "stay"}),
        json!({"code": "forced", "need": 12_000.0, "room": 3_400_000.0}),
        json!({"code": "new", "need": 12_000.0, "room": 3_400_000.0}),
        json!({"code": "no_room", "need": 12_000.0, "room": null}),
        json!({"code": "gain", "to": "r", "gain": 900_000.0, "se": 100_000.0, "k": 2.0,
               "stay": cost(2_000_000.0, 0.0), "move": cost(0.0, 1_100_000.0)}),
        json!({"code": "what", "n": 1}),
    ];
    for r in cases {
        let s = why_of(Some("r"), r.clone());
        assert!(
            !s.is_empty() && !s.contains('{') && !s.contains('"'),
            "{r} ⇒ {s}"
        );
    }
    assert_eq!(
        why_of(Some("r"), json!({"code": "text", "text": "策略自己的话"})),
        "策略自己的话"
    );
    // 换过去的那一句写得出省下多少、门槛多少（A6）。
    assert_eq!(
        why_of(
            Some("r"),
            json!({"code": "gain", "to": "r", "gain": 900_000.0, "se": 100_000.0, "k": 2.0,
                   "stay": cost(2_000_000.0, 0.0), "move": cost(0.0, 1_100_000.0)})
        ),
        copy_core::copy_text(
            "beRotation.reason.gain",
            &[
                ("to", &account_text("r")),
                ("stuck", "200 万"),
                ("rewrite", "110 万"),
                ("gain", "90 万"),
                ("bar", "20 万"),
            ]
        )
    );
}

/// ★ 同一个码与数：会话那一形的 `seat.why` 与换号记录的 `because` 写出同一句（账本里存码 ＋ 数原样，读的时候同一处写）。
#[test]
fn the_log_and_the_seat_say_the_same_sentence_for_the_same_reason() {
    let r = json!({"code": "forced", "need": 12_000.0, "room": 3_400_000.0});
    let rows = log_rows(
        crate::agents::fake::AGENT_KIND,
        &[book::Log {
            at: 1,
            from: "j".into(),
            to: "r".into(),
            cause: book::Cause::Unusable,
            why: Some(r.to_string()),
            saw: None,
        }],
    );
    assert_eq!(rows[0].because, why_of(Some("r"), r));
    let home = Home::new("why");
    let ctx = home.ctx();
    home.saw(&ctx, S1);
    seen(&ctx, "a", 0.4, None);
    let v = session_view(&ctx, &home, S1);
    for w in v.seat.iter().filter_map(|s| s.why.as_deref()).chain(
        v.decision
            .iter()
            .flat_map(|d| d.why.iter().map(|r| r.why.as_str())),
    ) {
        assert!(!w.contains('{'), "理由不漏 JSON：{w}");
    }
}

/// ★ 规则摘要里的数照一处写成字（至多两位小数、去尾零）、百分照整句键：12.5 ⇒「12.5%」；0.1 + 0.2 ⇒「0.3%」（不露浮点尾巴）。
#[test]
fn a_rule_writes_its_number_once_without_float_noise() {
    let sep = copy_core::copy_text("kit.text.sep", &[]);
    for (v, text) in [(12.5_f64, "12.5"), (0.1_f64 + 0.2, "0.3")] {
        let home = Home::new("rule-num");
        let ctx = home.ctx();
        home.settings_of(
            "by-reset",
            json!({"force": v, "accounts": [{"start": true}]}),
        );
        let got = view_with(
            &ctx,
            &RotationViewReq {
                target: RotTarget::Strategy {
                    strategy: "by-reset".into(),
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
        let force = got
            .board
            .all
            .iter()
            .find(|c| c.key == "force")
            .expect("force")
            .clone();
        let want = format!(
            "{}{sep}{}",
            force.label.0,
            copy_core::copy_text("rot.day.v", &[("v", text)])
        );
        assert_eq!(rule_of(&force), want);
    }
}

/// ★ 轮换页后端写好的那几格字由类型说是写好的字（`Words`，格目录记成 `text`），不是字符串：号牌计量的窗名（`meters[].label`）·
/// 24 小时条一段的两刻钟点 · 段上那一格 · 悬停那一句（`segs[].fromText` · `toText` · `text` · `tip`）· 设置格的标签（`label`）。
#[test]
fn the_words_the_board_writes_are_words_by_type() {
    let home = Home::new("board-words");
    let ctx = home.ctx();
    seen(&ctx, "b", 0.4, None);
    home.settings_of("by-reset", json!({"capKind": "hard", "caps": {"5h": [{"from": 0, "to": 600, "v": 0}, {"from": 600, "to": 1440, "v": 80}]},
                       "accounts": [{"start": true}, {"id": "b"}]}));
    let v = view_with(
        &ctx,
        &RotationViewReq {
            target: RotTarget::Strategy {
                strategy: "by-reset".into(),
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
    let (node, _) = crate::faces::cells_catalog::node_of(&v).expect("走得通");
    let mut cells = std::collections::BTreeMap::new();
    let mut holes = Vec::new();
    crate::faces::cells_catalog::walk(&node, "", &[], &mut cells, &mut holes);
    // 照末段认（总体那一格 `board.all[]` · 号那一行 `board.rows[].cells[]`），每种至少走到一处（正控）。
    let want = [
        "meters[].label",
        "all[].label",
        "cells[].label",
        "segs[].fromText",
        "segs[].toText",
        "segs[].text",
        "segs[].tip",
    ];
    for tail in want {
        let hit: Vec<_> = cells
            .values()
            // 只看号牌（`accounts[]`）与设置格（`board`）；时间线那一段（`timeline`）是另一个类型，不在这一条里。
            .filter(|c| c.path.starts_with("board.") || c.path.starts_with("accounts[]."))
            .filter(|c| c.path.ends_with(&format!(".{tail}")))
            .collect();
        assert!(
            !hit.is_empty(),
            "视图里没走到 …{tail}：{:#?}",
            cells.keys().collect::<Vec<_>>()
        );
        for c in hit {
            assert_eq!(c.kind, "text", "{} 该是 `Words`：{c:?}", c.path);
        }
    }
}

/// 一个号在换号记录的 `saw` 里：一窗 `5h`，用了 `used`。
fn saw_acct(id: &str, used: f64) -> book::SawAcct {
    book::SawAcct {
        id: id.into(),
        windows: vec![book::SawWin {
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

/// 会话那一形，带记录的上限与「快照只给变了的号」。
fn session_view_paged(
    ctx: &Ctx,
    home: &Home,
    sid: &str,
    limit: Option<u64>,
    saw_changed: Option<bool>,
) -> RotationViewReply {
    view_with(
        ctx,
        &RotationViewReq {
            target: RotTarget::Session { sid: sid.into() },
            hours: None,
            limit,
            saw_changed,
        },
        now(),
        &crate::common::time::Tz::default(),
        &home.alive(),
    )
    .expect("读得到")
}

/// ★ 换号记录可限条数 · 快照只给变了的号：记了 3 条、各带两号的 `saw`（第二条只动了 b）。
/// `limit: 2` ⇒ 后两条，`logPage` ＝ `{3, 准数, 往更早续交 3}`；`sawChanged` ⇒ 头一条两号、第二条只剩 b；
/// 都不给 ⇒ 3 条整份，序列化出来没有 `logPage` 键。
#[test]
fn a_session_view_can_cut_the_log_and_thin_its_snapshots() {
    let home = Home::new("logpage");
    let ctx = home.ctx();
    home.saw(&ctx, S1);
    rotation::relay_change(&ctx.hop.store, &home.own(), |b| {
        let s = b.sessions.get_mut(S1).expect("记了");
        for (at, b_used) in [(1, 0.1), (2, 0.2), (3, 0.2)] {
            s.push_log(book::Log {
                at,
                from: "a".into(),
                to: "b".into(),
                cause: book::Cause::Order,
                why: None,
                saw: Some(book::Saw {
                    accounts: vec![saw_acct("a", 0.5), saw_acct("b", b_used)],
                    pace: None,
                    spread: None,
                    context: None,
                }),
            });
        }
        true
    })
    .expect("write");
    let ats = |v: &RotationViewReply| v.log.iter().map(|r| r.log.at).collect::<Vec<_>>();
    let ids = |r: &RotLogRow| {
        r.log
            .saw
            .as_ref()
            .map(|s| s.accounts.iter().map(|a| a.id.clone()).collect::<Vec<_>>())
            .unwrap_or_default()
    };

    let whole = session_view_paged(&ctx, &home, S1, None, None);
    assert_eq!(ats(&whole), [1, 2, 3]);
    assert!(whole.log.iter().all(|r| ids(r) == ["a", "b"]));
    assert_eq!(whole.log_page, None);
    let json = serde_json::to_value(&whole).expect("序列化");
    assert!(
        json.get("logPage").is_none(),
        "不给上限 ⇒ 没有 logPage 这一键"
    );

    let cut = session_view_paged(&ctx, &home, S1, Some(2), None);
    assert_eq!(ats(&cut), [2, 3]);
    assert_eq!(
        cut.log_page,
        Some(cmd_wire::accounts::rotation::RotLogPage {
            total: 3,
            exact: true,
            next: Some(3),
        })
    );

    let thin = session_view_paged(&ctx, &home, S1, None, Some(true));
    assert_eq!(ats(&thin), [1, 2, 3]);
    assert_eq!(ids(&thin.log[0]), ["a", "b"]);
    assert_eq!(ids(&thin.log[1]), ["b"]);
    assert!(ids(&thin.log[2]).is_empty());
    assert_eq!(thin.log_page, None);
}
