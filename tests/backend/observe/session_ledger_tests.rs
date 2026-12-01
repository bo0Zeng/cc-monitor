//! 「会话 / tmux 账本（会话表 · tmux 快照 · 容器判定 · 可重连判定）进那台后端；monitor 只收成品帧」· 可恢复性由容器定。
//!
//! 一张真值表钉 `observe::session_ledger` 的全部裁决：摘除按 cause ＋ 摘除之后才起的快照 · 只收割可重连的（活的只认 pidfile）·
//! 按会话句柄认会话（改名不算关）· 一个会话里几个窗格各挂各的 · 不可观测不收割 · 每一份快照推出（没报过的）可重连 · 清单压到快照之后。
use super::*;
use crate::wire::SessionFaceExt as _;
use crate::wire::{Frame, WireLife};

/// watcher 摘一条的两种：真走了 · 被顶替了（顶替它的那条叫 `<sid>-new`）。
#[derive(Debug, Clone, Copy)]
enum Cause {
    Gone,
    Superseded,
}

/// 账本补发的离开那一帧说的去向（`face.life`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Went {
    Reconnectable,
    Ended,
}

fn went(f: &crate::wire::SessionLeft) -> Went {
    match f.face.life {
        WireLife::Reconnectable => Went::Reconnectable,
        WireLife::Ended { .. } | WireLife::Gone => Went::Ended,
        ref other => panic!("离开那一帧的一生只该是可重连 · 已结束 · 记录已不在，却是 {other:?}"),
    }
}

/// 账本的一格输入：一帧（要发出去的）或一份 tmux 观测（观测不再是帧）。
#[expect(
    clippy::large_enum_variant,
    reason = "判据的输入序列，几十格；装箱只为过这条，读着更绕"
)]
enum Ev {
    F(Frame),
    T(String, Option<&'static str>),
    Probe,
}

impl From<Frame> for Ev {
    fn from(f: Frame) -> Self {
        Ev::F(f)
    }
}

fn listed() -> Ev {
    Frame::SessionsReplayed(crate::wire::SessionsReplayed {}).into()
}

fn added(sid: &str) -> Ev {
    Frame::SessionAdded(crate::wire::SessionAdded {
        sid: sid.into(),
        agent_kind: "claude".to_string(),
        background: false,
        cwd: None,
        project_dir: None,
        name: None,
        path: None,
        face: crate::wire::SessionFace::of(crate::wire::Life::Live {
            activity: None,
            host: None,
        }),
        name_face: crate::history::search_rules::name_face(&Default::default()),
        hidden: None,
        container: None,
        pid: 0,
    })
    .into()
}

fn removed(sid: &str, cause: Cause) -> Ev {
    let by = matches!(cause, Cause::Superseded).then(|| format!("{sid}-new"));
    Frame::session_left(sid.into(), crate::wire::Life::Ended, by, None).into()
}

/// `tmux ls -F` 的一行（8 列：…⇥活动窗格的 `@ccm_sid`⇥`#{session_id}`⇥各窗格的 `@ccm_sid`，空格分隔）。
fn row(id: &str, name: &str, sids: &[&str]) -> String {
    let lead = sids.first().copied().unwrap_or("");
    format!("{name}\t/w\tzsh\t0\t1\t{lead}\t{id}\t{} \n", sids.join(" "))
}

/// 一份可观测的快照：`(句柄, 会话名, 各窗格挂着的 sid)`。
fn tmux(rows: &[(&str, &str, &[&str])]) -> Ev {
    if rows.is_empty() {
        return Ev::T(String::new(), Some("zero_sessions"));
    }
    Ev::T(rows.iter().map(|(i, n, s)| row(i, n, s)).collect(), None)
}

fn unobservable() -> Ev {
    Ev::T(String::new(), Some("unobservable"))
}

/// 喂一串帧，收每一帧的「发不发」与补发的成品（按 `(sid, 成品)` 记；清单记成 `("*", None)`）。
/// `Ev::Probe` = 一份观测从这一刻起了（watcher 每起一次探测都告诉账本）。
fn run(frames: Vec<Ev>) -> (Vec<bool>, Vec<(String, Option<Went>)>) {
    let mut l = SessionLedger::new();
    let mut passed = Vec::new();
    let mut out = Vec::new();
    for f in frames {
        let (pass, extra) = match f {
            Ev::F(f) => l.on_frame(&f),
            Ev::T(raw, o) => (true, l.on_tmux(&raw, o)),
            Ev::Probe => {
                l.observing();
                (true, Vec::new())
            }
        };
        passed.push(pass);
        for e in extra {
            match e {
                Frame::SessionLeft(s) => {
                    let w = went(&s);
                    out.push((s.sid, Some(w)))
                }
                Frame::SessionsReplayed(_) => out.push(("*".into(), None)),
                other => panic!("账本只该补发成品与清单，却补了 {other:?}"),
            }
        }
    }
    (passed, out)
}

use Went::{Ended as E, Reconnectable as R};

fn fates(v: &[(&str, Went)]) -> Vec<(String, Option<Went>)> {
    v.iter().map(|(s, f)| (s.to_string(), Some(*f))).collect()
}

/// 一份「起了、回来了」的观测（探测在摘除之后起）。
fn fresh(rows: &[(&str, &str, &[&str])]) -> [Ev; 2] {
    [Ev::Probe, tmux(rows)]
}

#[test]
fn removal_is_judged_by_cause_then_by_a_snapshot_taken_after_it() {
    // superseded 恒已结束（快照里那一格已改挂新 sid）· gone ⇒ 等一份摘除之后才起的快照：挂着 ⇒ 可重连 · 不挂 ⇒ 已结束。
    let mut evs = vec![added("a"), added("b"), added("c")];
    evs.extend(fresh(&[("$1", "ta", &["a"]), ("$2", "tb", &["b"])]));
    evs.push(removed("a", Cause::Superseded));
    evs.push(removed("b", Cause::Gone));
    evs.push(removed("c", Cause::Gone));
    evs.extend(fresh(&[("$1", "ta", &[]), ("$2", "tb", &["b"])]));
    let (_, out) = run(evs);
    assert_eq!(out, fates(&[("a", E), ("b", R), ("c", E)]));
}

/// claude 退出与快照的先后不再让去向翻一次：摘除之前起的那份（它回来时还挂着 / 还没打上标）不裁，等下一份。
#[test]
fn a_snapshot_started_before_the_removal_does_not_judge_it() {
    // ① 快照起于摘除之前、回来时 tmux 会话还在；摘除之后那一份里会话已随 claude 关了 ⇒ 只一格「已结束」。
    let mut evs = vec![added("a"), Ev::Probe, removed("a", Cause::Gone)];
    evs.push(tmux(&[("$1", "t", &["a"])]));
    evs.extend(fresh(&[]));
    let (_, out) = run(evs);
    assert_eq!(out, fates(&[("a", E)]), "先报可重连、再翻已结束");

    // ② 快照起于打标之前（claude 刚起就退）：那份里没挂它；摘除之后那一份挂着 ⇒ 只一格「可重连」。
    let mut evs = vec![added("b"), Ev::Probe, removed("b", Cause::Gone)];
    evs.push(tmux(&[("$1", "t", &[])]));
    evs.extend(fresh(&[("$1", "t", &["b"])]));
    let (_, out) = run(evs);
    assert_eq!(out, fates(&[("b", R)]), "先报已结束、再翻可重连");
}

#[test]
fn a_removal_waits_for_an_observation_and_asks_for_one() {
    let mut l = SessionLedger::new();
    l.on_frame(&Frame::SessionAdded(crate::wire::SessionAdded {
        sid: "a".into(),
        agent_kind: "claude".to_string(),
        background: false,
        cwd: None,
        project_dir: None,
        name: None,
        path: None,
        face: crate::wire::SessionFace::of(crate::wire::Life::Live {
            activity: None,
            host: None,
        }),
        name_face: crate::history::search_rules::name_face(&Default::default()),
        hidden: None,
        container: None,
        pid: 0,
    }));
    assert!(!l.awaits_observation());
    let Ev::F(gone) = removed("a", Cause::Gone) else {
        unreachable!()
    };
    let (pass, extra) = l.on_frame(&gone);
    assert!(!pass && extra.is_empty(), "摘除那一帧不发，去向等观测");
    assert!(l.awaits_observation(), "要一份摘除之后才起的观测");
    l.observing();
    assert!(!l.awaits_observation());
    let (_, out) = run(vec![
        added("z"),
        removed("z", Cause::Gone),
        removed("zz", Cause::Gone),
        Ev::Probe,
        unobservable(),
    ]);
    assert_eq!(
        out,
        fates(&[("z", E)]),
        "看不见 tmux ⇒ 照它裁；不认识的 sid 不说话"
    );
}

/// 活不活只认 pidfile / pidfd：tmux 那边怎么变（改名 · 标签不见 · 会话关了）都不把活会话裁成已结束。
#[test]
fn tmux_never_ends_a_live_session() {
    // 标签不见了（几份都不见）。
    let (_, out) = run(vec![
        added("live"),
        tmux(&[("$1", "t", &["live"])]),
        tmux(&[("$1", "t", &[])]),
        tmux(&[("$1", "t", &[])]),
        tmux(&[("$1", "t", &[])]),
    ]);
    assert_eq!(out, Vec::new(), "标签不见了");
    // 它所在的 tmux 会话关了（claude 若真随之退出，会有它自己的摘除）。
    let (_, out) = run(vec![
        added("live"),
        tmux(&[("$1", "t", &["live"])]),
        tmux(&[]),
    ]);
    assert_eq!(out, Vec::new(), "会话关了");
}

/// 活会话 / 可重连会话所在的 tmux 会话改名：按句柄认，一格都不报。
#[test]
fn renaming_a_tmux_session_changes_nothing() {
    let (_, out) = run(vec![
        added("live"),
        tmux(&[("$1", "work", &["live"]), ("$2", "idle", &["old"])]),
        tmux(&[("$1", "work2", &["live"]), ("$2", "idle2", &["old"])]),
        tmux(&[("$1", "work2", &["live"]), ("$2", "idle2", &["old"])]),
    ]);
    assert_eq!(out, fates(&[("old", R)]), "只该有起初那一格可重连");
}

/// 一个 tmux 会话里两个窗格各跑一个 claude：都挂着，谁也不被裁；一个退了 ⇒ 它可重连，另一个照旧活。
#[test]
fn two_claudes_in_one_tmux_session_are_both_bound() {
    let mut evs = vec![
        added("a"),
        added("b"),
        tmux(&[("$1", "t", &["a", "b"])]),
        tmux(&[("$1", "t", &["b", "a"])]),
        removed("a", Cause::Gone),
    ];
    evs.extend(fresh(&[("$1", "t", &["a", "b"])]));
    evs.push(tmux(&[("$1", "t", &["a", "b"])]));
    let (_, out) = run(evs);
    assert_eq!(out, fates(&[("a", R)]));
}

#[test]
fn a_closed_tmux_session_ends_its_reconnectable_at_once() {
    // 句柄消失 = 确证关了 ⇒ 不等去抖；同一个 sid 还挂在别的会话里就不算。
    let mut evs = vec![added("idle"), added("twice")];
    evs.extend(fresh(&[
        ("$1", "t1", &["idle"]),
        ("$2", "t2", &["twice"]),
        ("$3", "t3", &["twice"]),
    ]));
    evs.push(removed("idle", Cause::Gone));
    evs.push(removed("twice", Cause::Gone));
    evs.extend(fresh(&[
        ("$1", "t1", &["idle"]),
        ("$2", "t2", &["twice"]),
        ("$3", "t3", &["twice"]),
    ]));
    evs.push(tmux(&[("$3", "t3", &["twice"])]));
    let (_, out) = run(evs);
    assert_eq!(out, fates(&[("idle", R), ("twice", R), ("idle", E)]));
}

/// 按句柄认会话：一个会话关了、同名的新会话同一刻就起来了 ⇒ 照样是「关了」。
#[test]
fn a_closed_session_whose_name_is_reused_at_once_still_ends_its_reconnectable() {
    let (_, out) = run(vec![
        tmux(&[("$1", "t", &["old"])]),
        tmux(&[("$2", "t", &[])]),
    ]);
    assert_eq!(out, fates(&[("old", R), ("old", E)]));
}

#[test]
fn a_reconnectable_missing_from_two_snapshots_is_reaped() {
    // tmux 会话还在、哪个窗格都不再挂它（去抖两份）⇒ 已结束。
    let (_, out) = run(vec![
        tmux(&[("$1", "t", &["gone"])]),
        tmux(&[("$1", "t", &[])]),
        tmux(&[("$1", "t", &[])]),
        tmux(&[("$1", "t", &[])]),
    ]);
    assert_eq!(out, fates(&[("gone", R), ("gone", E)]));
}

#[test]
fn an_unobservable_snapshot_reaps_nothing_and_releases_the_held_list() {
    let (passed, out) = run(vec![
        added("a"),
        listed(),
        unobservable(),
        unobservable(),
        unobservable(),
    ]);
    assert!(!passed[1], "清单在第一份快照之前压住");
    assert_eq!(
        out,
        vec![("*".to_string(), None)],
        "不可观测：不收割、不推导，只放清单"
    );
}

#[test]
fn the_first_observable_snapshot_announces_reconnectables_before_the_list() {
    // 新连接从 tmux 自己推出可重连（挂着 `@ccm_sid`、却不在活会话里的），**先于**清单。
    // 之后的快照照样推：后来才出现的 `later` 也报一次；已报过的 `old` 不重报。
    let (passed, out) = run(vec![
        added("live"),
        listed(),
        tmux(&[
            ("$1", "t1", &["live"]),
            ("$2", "t2", &["old"]),
            ("$3", "t3", &[]),
        ]),
        tmux(&[
            ("$1", "t1", &["live"]),
            ("$2", "t2", &["old"]),
            ("$4", "t4", &["later"]),
        ]),
    ]);
    assert_eq!(passed, vec![true, false, true, true]);
    assert_eq!(
        out,
        vec![
            ("old".to_string(), Some(R)),
            ("*".to_string(), None),
            ("later".to_string(), Some(R))
        ],
    );
}

#[test]
fn a_tagged_session_on_a_server_that_started_after_the_backend_is_announced() {
    // 后端先起：第一份快照是「零会话」（可观测）；tmux server 后起、上面挂着 `@ccm_sid` 的会话 ⇒ 可重连（只报一次；它关了 ⇒ 已结束）。
    let (_, out) = run(vec![
        listed(),
        tmux(&[]),
        tmux(&[("$0", "late", &["sid-late"])]),
        tmux(&[("$0", "late", &["sid-late"])]),
        tmux(&[]),
    ]);
    assert_eq!(
        out,
        vec![
            ("*".to_string(), None),
            ("sid-late".to_string(), Some(R)),
            ("sid-late".to_string(), Some(E))
        ]
    );
}

#[test]
fn a_session_that_comes_back_leaves_reconnectable_and_the_list_passes_once_tmux_was_seen() {
    let mut evs = vec![tmux(&[("$1", "t", &["a"])]), added("a"), listed()];
    evs.push(removed("a", Cause::Gone));
    evs.extend(fresh(&[("$1", "t", &["a"])]));
    evs.push(added("a"));
    evs.push(removed("a", Cause::Gone));
    evs.extend(fresh(&[]));
    let (passed, out) = run(evs);
    assert!(passed[2], "快照已经到过 ⇒ 清单不压");
    // 起初 `a` 不活 ⇒ 推导为可重连；又活了 ⇒ 摘掉；离开 ⇒ 可重连；又活了；离开时 tmux 已关 ⇒ 已结束。
    assert_eq!(out, fates(&[("a", R), ("a", R), ("a", E)]));
}

fn status(sid: &str) -> Frame {
    Frame::SessionStatus(crate::wire::SessionStatus {
        sid: sid.into(),
        face: crate::wire::SessionFace::of(crate::wire::Life::Live {
            activity: None,
            host: None,
        }),
        name_face: crate::history::search_rules::name_face(&Default::default()),
        path: None,
    })
}

/// 一帧 `session_left` 的那颗点。
fn dot_of(f: &Frame) -> (String, crate::wire::SessionDot) {
    match f {
        Frame::SessionLeft(crate::wire::SessionLeft { sid, face }) => (sid.clone(), face.dot),
        other => panic!("该是 session_left，却是 {other:?}"),
    }
}

/// 进程状态文件被重扫推来一帧陈旧的 `session_status`：那条已经不活了 ⇒ 不发（「已结束」不会被它改回活的）。
#[test]
fn a_status_for_a_session_that_is_not_live_is_not_sent() {
    let mut l = SessionLedger::new();
    let Ev::F(a) = added("a") else { unreachable!() };
    l.on_frame(&a);
    assert!(l.on_frame(&status("a")).0, "活着的照发");
    let Ev::F(r) = removed("a", Cause::Superseded) else {
        unreachable!()
    };
    l.on_frame(&r);
    assert_eq!(
        l.on_frame(&status("a")),
        (false, Vec::new()),
        "已结束的不发"
    );
    assert!(!l.on_frame(&status("never")).0, "从没活过的不发");
}

/// 记录在不在由账本管：已结束的那条，问过说记录不在 ⇒ 每条连接一帧「记录已不在」；又在了 ⇒ 回已结束；活的 · 可重连的不动。
#[test]
fn a_record_seen_flips_an_ended_session_between_ended_and_gone() {
    use crate::wire::SessionDot as D;
    let mut l = SessionLedger::new();
    for f in [added("x"), added("y"), added("z")] {
        let Ev::F(f) = f else { unreachable!() };
        l.on_frame(&f);
    }
    let Ev::F(r) = removed("x", Cause::Superseded) else {
        unreachable!()
    };
    let (_, said) = l.on_frame(&r);
    assert_eq!(
        said.iter().map(dot_of).collect::<Vec<_>>(),
        [("x".into(), D::Ended)]
    );
    assert_eq!(
        l.on_record("x", false)
            .iter()
            .map(dot_of)
            .collect::<Vec<_>>(),
        [("x".into(), D::Gone)]
    );
    assert!(l.on_record("x", false).is_empty(), "没翻不重发");
    assert_eq!(
        l.on_record("x", true)
            .iter()
            .map(dot_of)
            .collect::<Vec<_>>(),
        [("x".into(), D::Ended)]
    );
    assert!(l.on_record("y", false).is_empty(), "活的不动");
    // z 退了、tmux 里还挂着 ⇒ 可重连；记录不在也不动它（接得回去）。
    let Ev::F(r) = removed("z", Cause::Gone) else {
        unreachable!()
    };
    l.on_frame(&r);
    l.observing();
    let said = l.on_tmux(&row("$1", "tz", &["z"]), None);
    assert_eq!(
        said.iter().map(dot_of).collect::<Vec<_>>(),
        [("z".into(), D::Exited)]
    );
    assert!(l.on_record("z", false).is_empty(), "可重连的不动");
    // 手上留着、从没说过的那条（只给那条连接答过已结束）也认。
    l.said_ended("k");
    assert_eq!(
        l.on_record("k", false)
            .iter()
            .map(dot_of)
            .collect::<Vec<_>>(),
        [("k".into(), D::Gone)]
    );
}

/// 出已结束那一刻，记录路径知道、而那份记录已经不在了 ⇒ 直接出「记录已不在」。
#[test]
fn an_ending_whose_record_is_already_missing_is_said_gone() {
    let mut l = SessionLedger::new();
    let missing = std::env::temp_dir().join("ccm-ledger-no-such-record.jsonl");
    let Ev::F(Frame::SessionAdded(mut a)) = added("x") else {
        unreachable!()
    };
    a.path = Some(missing.to_string_lossy().into_owned());
    l.on_frame(&Frame::SessionAdded(a));
    let Ev::F(r) = removed("x", Cause::Superseded) else {
        unreachable!()
    };
    let (_, said) = l.on_frame(&r);
    assert_eq!(
        said.iter().map(dot_of).collect::<Vec<_>>(),
        [("x".into(), crate::wire::SessionDot::Gone)]
    );
}

/// 宣告时判的号（脸上那一格）离开「活」之后照旧在脸上：可重连 · 已结束 · 记录已不在那几张都带它；没判出号的不带。
#[test]
fn the_account_said_at_announce_stays_on_the_faces_after_it_leaves() {
    let mut l = SessionLedger::new();
    let with = |sid: &str, account: Option<&str>| match added(sid) {
        Ev::F(Frame::SessionAdded(mut a)) => {
            a.face = a.face.under(account.map(str::to_string));
            Frame::SessionAdded(a)
        }
        _ => unreachable!(),
    };
    let accounts = |fs: Vec<Frame>| -> Vec<(String, Option<String>)> {
        fs.into_iter()
            .filter_map(|f| match f {
                Frame::SessionLeft(s) => Some((s.sid, s.face.account)),
                _ => None,
            })
            .collect()
    };
    let gone = |sid: &str| match removed(sid, Cause::Superseded) {
        Ev::F(f) => f,
        _ => unreachable!(),
    };
    l.on_frame(&with("a", Some("b")));
    l.on_frame(&with("z", None));
    let (_, out) = l.on_frame(&gone("a"));
    assert_eq!(
        accounts(out),
        vec![("a".to_string(), Some("b".to_string()))]
    );
    let (_, out) = l.on_frame(&gone("z"));
    assert_eq!(accounts(out), vec![("z".to_string(), None)]);
    // 记录在不在翻了（已结束 ⇄ 记录已不在）那一张也带。
    assert_eq!(
        accounts(l.on_record("a", false)),
        vec![("a".to_string(), Some("b".to_string()))]
    );
}

#[test]
fn a_session_outside_tmux_leaves_in_exactly_one_frame_that_says_ended() {
    // 宣告时就知道不在 tmux 里（容器 `none`）⇒ 退出那一刻不必等 tmux 观测：只一帧，脸上的一生是已结束。
    let mut l = SessionLedger::new();
    let Ev::F(Frame::SessionAdded(mut a)) = added("a") else {
        unreachable!()
    };
    a.container = Some(crate::wire::SessionContainer::None);
    l.on_frame(&Frame::SessionAdded(a));
    let Ev::F(gone) = removed("a", Cause::Gone) else {
        unreachable!()
    };
    let (pass, extra) = l.on_frame(&gone);
    let mut out: Vec<Frame> = extra;
    if pass {
        out.insert(0, gone);
    }
    assert_eq!(out.len(), 1, "离开「活」只该一帧：{out:?}");
    let Frame::SessionLeft(s) = &out[0] else {
        panic!("那一帧该是离开那一帧：{:?}", out[0])
    };
    assert_eq!(s.face.life, WireLife::Ended { by: None });
}

#[test]
fn a_session_in_a_hosted_terminal_leaves_in_exactly_one_frame_that_says_ended() {
    // 托管的 Claude 一退终端就跟着收（10-05）⇒ 没有「可重连」：离开当场一帧已结束，不等 tmux 观测，之后的观测也不再报它。
    let mut l = SessionLedger::new();
    let Ev::F(Frame::SessionAdded(mut a)) = added("a") else {
        unreachable!()
    };
    a.container = Some(crate::wire::SessionContainer::Managed {
        terminal: Some("h-1".into()),
    });
    l.on_frame(&Frame::SessionAdded(a));
    let Ev::F(gone) = removed("a", Cause::Gone) else {
        unreachable!()
    };
    let (pass, extra) = l.on_frame(&gone);
    let mut out: Vec<Frame> = extra;
    if pass {
        out.insert(0, gone);
    }
    assert_eq!(out.len(), 1, "离开「活」只该一帧：{out:?}");
    let Frame::SessionLeft(s) = &out[0] else {
        panic!("那一帧该是离开那一帧：{:?}", out[0])
    };
    assert_eq!(s.face.life, WireLife::Ended { by: None });
    assert!(l
        .on_tmux("", Some("zero_sessions"))
        .iter()
        .all(|f| !matches!(f, Frame::SessionLeft(_))));
    assert!(!l.reconnectable().contains("a"));
}

/// 宣告时 pidfile 说接进去没有意义（`attachable: false`）⇒ 程序退了、tmux 会话还在那一张脸照旧不给「在终端里打开」；
/// 没说的那一条照给（只在别的机器上看才给）。
#[test]
fn a_reconnectable_announced_as_unattachable_cannot_be_attached() {
    let mut l = SessionLedger::new();
    for (sid, attachable) in [("a", Some(false)), ("b", None)] {
        let Ev::F(f) = added(sid) else { unreachable!() };
        l.announced(sid, attachable);
        l.on_frame(&f);
    }
    let both = [row("$1", "ta", &["a"]), row("$2", "tb", &["b"])].concat();
    l.on_tmux(&both, None);
    for sid in ["a", "b"] {
        let Ev::F(gone) = removed(sid, Cause::Gone) else {
            unreachable!()
        };
        l.on_frame(&gone);
    }
    l.observing();
    let mut attach = std::collections::BTreeMap::new();
    for f in l.on_tmux(&both, None) {
        if let Frame::SessionLeft(s) = f {
            assert_eq!(s.face.life, WireLife::Reconnectable, "{}", s.sid);
            attach.insert(s.sid.clone(), s.face.can.view.clone());
        }
    }
    assert_eq!(
        attach.get("a"),
        Some(&crate::wire::CanView::No {
            why: crate::common::cells::Words(copy_core::copy_text(
                "sessionState.unattachable.why",
                &[]
            ))
        })
    );
    assert!(
        matches!(
            attach.get("b"),
            Some(crate::wire::CanView::Yes {
                open: crate::wire::TermOpen::Attach { .. },
                ..
            })
        ),
        "{:?}",
        attach.get("b")
    );
}

/// 后端常驻整台、会话来来去去：说过已结束的至多记 [`LEDGER_ENDED_KEEP`] 条（先进先出，挤出的那条问记录在不在不再翻帧）；
/// 出已结束那一刻号与「接不进去」那两格摘掉，号随已结束那一格留着（翻帧照旧带它）；可重连的照旧带这两格。
#[test]
fn the_ended_ledger_is_bounded_and_an_ending_drops_its_account_and_attach_cells() {
    let mut l = SessionLedger::new();
    let gone = |sid: &str| match removed(sid, Cause::Superseded) {
        Ev::F(f) => f,
        _ => unreachable!(),
    };
    let n = LEDGER_ENDED_KEEP + 3;
    for i in 0..n {
        let sid = format!("s{i}");
        let Ev::F(Frame::SessionAdded(mut a)) = added(&sid) else {
            unreachable!()
        };
        a.face = a.face.under(Some(format!("acct{i}")));
        l.announced(&sid, Some(false));
        l.on_frame(&Frame::SessionAdded(a));
        l.on_frame(&gone(&sid));
        assert!(
            !l.accounts.contains_key(&sid),
            "结束了号那一格还留着：{sid}"
        );
        assert!(
            !l.unattachable.contains(&sid),
            "结束了接不进去那一格还留着：{sid}"
        );
    }
    assert_eq!(l.ended.len(), LEDGER_ENDED_KEEP, "已结束那一格没封顶");
    assert_eq!(
        l.ended_order.len(),
        l.ended.len(),
        "先后那一列与已结束那一格对不上"
    );
    for i in 0..3 {
        assert!(
            l.on_record(&format!("s{i}"), false).is_empty(),
            "挤出去的 s{i} 还在翻帧"
        );
    }
    let last = format!("s{}", n - 1);
    let out = l.on_record(&last, false);
    let [Frame::SessionLeft(s)] = out.as_slice() else {
        panic!("最近那条记录不在没翻一帧：{out:?}")
    };
    assert_eq!(
        s.face.account.as_deref(),
        Some(format!("acct{}", n - 1).as_str())
    );
    assert_eq!(s.face.life, WireLife::Gone);
    // 又活了 ⇒ 不再是说过已结束的（两列一起摘）。
    let Ev::F(back) = added(&last) else {
        unreachable!()
    };
    l.on_frame(&back);
    assert!(!l.ended.contains_key(&last) && !l.ended_order.contains(&last));
}

/// 可重连那一帧带号与「接不进去」：等裁成可重连的 · 收割成已结束之后又被 tmux 推回可重连的，帧上与半路接上来补的那一份都带。
#[test]
fn a_reconnectable_keeps_its_account_and_attach_cells_even_after_it_was_ended() {
    let mut l = SessionLedger::new();
    let Ev::F(Frame::SessionAdded(mut a)) = added("r") else {
        unreachable!()
    };
    a.face = a.face.under(Some("acct-r".into()));
    l.announced("r", Some(false));
    l.on_frame(&Frame::SessionAdded(a));
    let here = row("$9", "tr", &["r"]);
    l.on_tmux(&here, None);
    let Ev::F(left) = removed("r", Cause::Gone) else {
        unreachable!()
    };
    l.on_frame(&left);
    l.observing();
    let faces = |fs: Vec<Frame>| -> Vec<(WireLife, Option<String>, bool)> {
        fs.into_iter()
            .filter_map(|f| match f {
                Frame::SessionLeft(s) if s.sid == "r" => Some((
                    s.face.life.clone(),
                    s.face.account.clone(),
                    matches!(s.face.can.view, crate::wire::CanView::No { .. }),
                )),
                _ => None,
            })
            .collect()
    };
    let want = (WireLife::Reconnectable, Some("acct-r".to_string()), true);
    assert_eq!(faces(l.on_tmux(&here, None)), vec![want.clone()]);
    // 连着两份都不挂它 ⇒ 收割成已结束（号挪进已结束那一格）。
    l.on_tmux(&row("$9", "tr", &[]), None);
    let reaped = faces(l.on_tmux(&row("$9", "tr", &[]), None));
    assert_eq!(reaped.len(), 1);
    assert!(matches!(reaped[0].0, WireLife::Ended { .. }), "{reaped:?}");
    assert_eq!(reaped[0].1.as_deref(), Some("acct-r"));
    // 又挂上 ⇒ 推回可重连：帧上 · 补的那一份都带号与接不进去。
    assert_eq!(faces(l.on_tmux(&here, None)), vec![want.clone()]);
    assert_eq!(faces(l.snapshot()), vec![want]);
}
