//! 计划是纯的：拿一份手搭的快照喂它，看出来的那几步。
use super::*;
use crate::accounts::manage::model::Manifest;
use crate::accounts::manage::scan::{DirState, Roots, Snapshot};
use std::collections::BTreeMap;

fn link(t: &str) -> Item {
    Item::Link {
        target: t.into(),
        dangling: false,
    }
}
fn file(mode: u32) -> Item {
    Item::File {
        mode: Some(mode),
        size: 2,
        mtime: None,
    }
}
fn dir(mode: u32, entries: &[(&str, Item)]) -> DirState {
    DirState {
        me: Some(Item::Dir { mode: Some(mode) }),
        entries: entries
            .iter()
            .map(|(n, i)| (n.to_string(), i.clone()))
            .collect::<BTreeMap<_, _>>(),
    }
}

/// `/h` 家；共享库有 skills · settings.json · agents · plans · projects · sessions，另有几项不在已知共享表里的
/// （accounts · x.bak · 登录刷新那把锁与它的属主记录）；清单里一个号 z。
fn snap(z: DirState) -> Snapshot {
    let text = r#"{"version":1,"sharedStore":"/h/.claude","accounts":[{"name":"z","email":"","configDir":"/h/.cc-monitor/accounts/z","isDefault":true}]}"#;
    let mut dirs = BTreeMap::new();
    dirs.insert("/h/.cc-monitor/accounts/z".to_string(), z);
    Snapshot {
        roots: Some(Roots {
            home: "/h".into(),
            shared: "/h/.claude".into(),
            accts: "/h/.cc-monitor/accounts".into(),
        }),
        manifest_text: Some(text.into()),
        manifest: Some(Manifest::parse(text)),
        shared: dir(
            0o700,
            &[
                ("skills", Item::Dir { mode: Some(0o755) }),
                ("settings.json", file(0o644)),
                ("agents", Item::Dir { mode: Some(0o700) }),
                ("plans", Item::Dir { mode: Some(0o700) }),
                ("projects", Item::Dir { mode: Some(0o700) }),
                ("sessions", Item::Dir { mode: Some(0o700) }),
                ("accounts", Item::Dir { mode: Some(0o755) }),
                ("x.bak", file(0o644)),
                (".oauth_refresh.lock", Item::Dir { mode: Some(0o700) }),
                (".oauth_refresh.lock.owner", file(0o600)),
            ],
        ),
        accts: dir(0o700, &[]),
        dirs,
        ..Snapshot::default()
    }
}

fn healthy() -> DirState {
    dir(
        0o700,
        &[
            ("skills", link("/h/.claude/skills")),
            ("settings.json", link("/h/.claude/settings.json")),
            ("agents", link("/h/.claude/agents")),
            ("plans", link("/h/.claude/plans")),
            ("projects", link("/h/.claude/projects")),
            ("sessions", link("/h/.claude/sessions")),
            (".credentials.json", file(0o600)),
        ],
    )
}

#[test]
fn share_items_take_only_the_known_shared_names() {
    assert_eq!(
        share_items(&snap(healthy()).shared),
        [
            "agents",
            "plans",
            "projects",
            "sessions",
            "settings.json",
            "skills"
        ]
    );
}

#[test]
fn repair_of_a_healthy_account_plans_nothing() {
    assert_eq!(plan_repair(&snap(healthy())).unwrap(), Plan::default());
}

#[test]
fn repair_plans_exactly_the_fixes() {
    let broken = dir(
        0o755,
        &[
            ("skills", link("/elsewhere")),
            (".credentials.json", file(0o644)),
            ("gone", link("/h/.claude/gone")),
            ("stats-cache.json", link("/h/.claude/stats-cache.json")),
            ("agents", link("/h/.claude/agents")),
            ("plans", link("/h/.claude/plans")),
            ("projects", link("/h/.claude/projects")),
            ("sessions", link("/h/.claude/sessions")),
        ],
    );
    let p = plan_repair(&snap(broken)).unwrap();
    let z = |n: &str| format!("/h/.cc-monitor/accounts/z/{n}");
    assert_eq!(
        p.ops,
        vec![
            Op::Chmod {
                mode: 0o700,
                at: "/h/.cc-monitor/accounts/z".into()
            },
            Op::Chmod {
                mode: 0o600,
                at: z(".credentials.json")
            },
            Op::Link {
                target: "/h/.claude/settings.json".into(),
                at: z("settings.json")
            },
            Op::Relink {
                target: "/h/.claude/skills".into(),
                at: z("skills")
            },
            Op::Remove(z("gone")),
            Op::Remove(z("stats-cache.json")),
        ]
    );
}

#[test]
fn add_plans_dir_links_and_manifest_and_refuses_duplicates() {
    let s = snap(healthy());
    let want = AddIntent {
        name: "b".into(),
        api_key: true,
        cred_file: None,
        make_default: false,
        agent: None,
    };
    let p = plan_add(&s, &want).unwrap();
    assert_eq!(
        p.ops.first(),
        Some(&Op::MkDir("/h/.cc-monitor/accounts/b".into()))
    );
    assert_eq!(p.ops.last(), Some(&Op::WriteManifest));
    let m = p.manifest.unwrap();
    assert_eq!(m.find("b").unwrap().auth_kind.as_deref(), Some("api-key"));
    let dup = AddIntent {
        name: "z".into(),
        ..want
    };
    assert_eq!(
        plan_add(&s, &dup).unwrap_err().code.as_deref(),
        Some("refused")
    );
}

/// Claude Code 按需才在配置根下建、各号该共用的那几个目录（自建的子代理 `agents` · 计划模式写的计划 `plans`：会话记录本来就共用，
/// 换个号接着那条会话也要找得到它的计划）：共享库里还没有也照样链 —— 不链的话 Claude Code 头一回用就在号里建一份实体，各号就分开了。
/// - 谁都没有 ⇒ 修复先在共享库里建出来，再给号链上；
/// - 只有一个号里有一份实体 ⇒ 把那一份挪进共享库当共用的那一份，再链回去；
/// - 两个号里各有一份 ⇒ 不替人合并：共享库里建一份空的，有实体的那两个只提示，其余照链。
///
/// 照 `agents` · `plans` 两个名字核（不是共享库里碰巧有的）；`telemetry` 是各号自己的（登在身份表里），不在这一族。
#[test]
fn the_shared_dirs_claude_makes_on_demand_are_linked_before_the_shared_store_has_them() {
    let acct = |n: &str| format!("/h/.cc-monitor/accounts/{n}");
    let two = |z: DirState, b: DirState| {
        let text = r#"{"version":1,"sharedStore":"/h/.claude","accounts":[{"name":"z","email":"","configDir":"/h/.cc-monitor/accounts/z","isDefault":true},{"name":"b","email":"","configDir":"/h/.cc-monitor/accounts/b","isDefault":false}]}"#;
        let mut s = snap(z);
        s.manifest_text = Some(text.into());
        s.manifest = Some(Manifest::parse(text));
        s.dirs.insert(acct("b"), b);
        s.shared.entries.remove("agents");
        s.shared.entries.remove("plans");
        s
    };
    let bare = || {
        let mut d = healthy();
        d.entries.remove("agents");
        d.entries.remove("plans");
        d
    };
    let with = |name: &str| {
        let mut d = bare();
        d.entries
            .insert(name.to_string(), Item::Dir { mode: Some(0o700) });
        d
    };
    let mk = |n: &str| Op::MkDir(format!("/h/.claude/{n}"));
    let ln = |who: &str, n: &str| Op::Link {
        target: format!("/h/.claude/{n}"),
        at: format!("{}/{n}", acct(who)),
    };
    // 谁都没有：建 · 链。
    let p = plan_repair(&two(bare(), bare())).unwrap();
    for n in ["agents", "plans"] {
        let made = p.ops.iter().position(|o| *o == mk(n));
        assert!(made.is_some(), "{n}：共享库里没建：{:?}", p.ops);
        for who in ["z", "b"] {
            let linked = p.ops.iter().position(|o| *o == ln(who, n));
            assert!(
                linked.is_some_and(|l| Some(l) > made),
                "{n}：{who} 没在建好之后链上：{:?}",
                p.ops
            );
        }
    }
    // 一个号里有实体：挪进共享库，那个号与别的号都链上；不另建。
    let p = plan_repair(&two(with("plans"), bare())).unwrap();
    let moved = Op::Move {
        from: format!("{}/plans", acct("z")),
        to: "/h/.claude/plans".into(),
    };
    let at = p.ops.iter().position(|o| *o == moved);
    assert!(at.is_some(), "z 的那份没挪进共享库：{:?}", p.ops);
    assert!(!p.ops.contains(&mk("plans")), "挪了还另建：{:?}", p.ops);
    for who in ["z", "b"] {
        let linked = p.ops.iter().position(|o| *o == ln(who, "plans"));
        assert!(linked > at, "{who} 没在挪好之后链上：{:?}", p.ops);
    }
    // 两个号里都有：建一份空的，只链没有的那一边；有的两个都只提示、不动。
    let p = plan_repair(&two(with("agents"), with("agents"))).unwrap();
    assert!(p.ops.contains(&mk("agents")), "{:?}", p.ops);
    assert!(
        !p.ops.iter().any(|o| matches!(o, Op::Move { .. })
            || *o == ln("z", "agents")
            || *o == ln("b", "agents")),
        "两份实体被动了：{:?}",
        p.ops
    );
    assert_eq!(
        p.notes.iter().filter(|n| n.contains("agents")).count(),
        2,
        "{:?}",
        p.notes
    );
    // 加号时也链（共享库里没有就先建）。
    let s = two(bare(), bare());
    let p = plan_add(
        &s,
        &AddIntent {
            name: "c".into(),
            api_key: true,
            cred_file: None,
            make_default: false,
            agent: None,
        },
    )
    .unwrap();
    for n in ["agents", "plans"] {
        assert!(p.ops.contains(&mk(n)), "{n}：{:?}", p.ops);
        assert!(p.ops.contains(&ln("c", n)), "{n}：{:?}", p.ops);
    }
}

/// 对齐：已知共享表里的一项共享库里新冒出来（`history.jsonl`）⇒ 每个号补一条链；按需才建的那几个谁都没有 ⇒ 建、都链；
/// 一个号有实体 ⇒ 共享库里建一份空的、别的号链上、那个号不动；两个号各有一份 ⇒ 建一份空的、两个号都不动；号里自己的实体（`skills`）不动；
/// 锁文件不链；只建目录 · 建链接；接好之后 ⇒ 空计划。
#[test]
fn aligning_links_every_shared_item_an_account_lacks_and_settles_to_nothing() {
    let acct = |n: &str| format!("/h/.cc-monitor/accounts/{n}");
    let text = r#"{"version":1,"sharedStore":"/h/.claude","accounts":[{"name":"z","email":"","configDir":"/h/.cc-monitor/accounts/z","isDefault":true},{"name":"b","email":"","configDir":"/h/.cc-monitor/accounts/b","isDefault":false}]}"#;
    let two = |z: DirState, b: DirState| {
        let mut s = snap(z);
        s.manifest_text = Some(text.into());
        s.manifest = Some(Manifest::parse(text));
        s.dirs.insert(acct("b"), b);
        s.shared.entries.remove("agents");
        s.shared.entries.remove("plans");
        s.shared.entries.insert("history.jsonl".into(), file(0o600));
        s
    };
    let bare = || {
        let mut d = healthy();
        d.entries.remove("agents");
        d.entries.remove("plans");
        d
    };
    let with = |n: &str| {
        let mut d = bare();
        d.entries.insert(n.into(), Item::Dir { mode: Some(0o700) });
        d
    };
    let mk = |n: &str| Op::MkDir(format!("/h/.claude/{n}"));
    let ln = |who: &str, n: &str| Op::Link {
        target: format!("/h/.claude/{n}"),
        at: format!("{}/{n}", acct(who)),
    };
    let p = plan_align(&two(bare(), bare())).unwrap();
    assert_eq!(
        p.ops,
        vec![
            mk("agents"),
            mk("plans"),
            ln("z", "agents"),
            ln("z", "history.jsonl"),
            ln("z", "plans"),
            ln("b", "agents"),
            ln("b", "history.jsonl"),
            ln("b", "plans"),
        ]
    );
    let mut own_skills = bare();
    own_skills.entries.remove("skills");
    own_skills
        .entries
        .insert("skills".into(), Item::Dir { mode: Some(0o700) });
    let p = plan_align(&two(own_skills, bare())).unwrap();
    assert!(
        !p.ops.iter().any(|o| match o {
            Op::Link { at, .. } | Op::Relink { at, .. } => at.ends_with("/z/skills"),
            Op::Remove(at) => at.ends_with("/skills"),
            _ => false,
        }),
        "号里自己的 skills 被动了：{:?}",
        p.ops
    );
    // 一个号里有实体：对齐不挪它 —— 共享库里建一份空的、别的号链上，有实体的那个号一步都不出（挪只在「修复」）。
    let p = plan_align(&two(with("plans"), bare())).unwrap();
    assert_eq!(
        p.ops,
        vec![
            mk("agents"),
            mk("plans"),
            ln("z", "agents"),
            ln("z", "history.jsonl"),
            ln("b", "agents"),
            ln("b", "history.jsonl"),
            ln("b", "plans"),
        ]
    );
    let p = plan_align(&two(with("agents"), with("agents"))).unwrap();
    assert!(p.ops.contains(&mk("agents")), "{:?}", p.ops);
    assert!(
        !p.ops.contains(&ln("z", "agents")) && !p.ops.contains(&ln("b", "agents")),
        "两份实体被动了：{:?}",
        p.ops
    );
    // 接好之后：空计划。
    assert_eq!(plan_align(&snap(healthy())).unwrap(), Plan::default());
}

/// 会话记录（`projects`）与在跑会话的那份登记（`sessions`）：后端只在共享库里找它们，所以各号必须链回共享库那一份。
/// 新机器上 `~/.claude` 里还没有这两个 ⇒ 建库 · 加号照样先在共享库里建出来再链 —— 不链的话那个号头一回起会话就在号里落一份实体，
/// 后端看不见那条会话。
#[test]
fn transcripts_and_live_session_records_are_linked_even_when_the_shared_store_has_none_yet() {
    let bare = || {
        let mut s = snap(healthy());
        s.shared.entries.remove("projects");
        s.shared.entries.remove("sessions");
        s
    };
    let mut s = bare();
    s.manifest = None;
    s.manifest_text = None;
    s.dirs.clear();
    let mk = |n: &str| Op::MkDir(format!("/h/.claude/{n}"));
    let ln = |who: &str, n: &str| Op::Link {
        target: format!("/h/.claude/{n}"),
        at: format!("/h/.cc-monitor/accounts/{who}/{n}"),
    };
    let p = plan_init(&s, "lab").unwrap();
    for n in ["projects", "sessions"] {
        let made = p.ops.iter().position(|o| *o == mk(n));
        let linked = p.ops.iter().position(|o| *o == ln("lab", n));
        assert!(made.is_some(), "{n}：共享库里没建：{:?}", p.ops);
        assert!(linked > made, "{n}：没在建好之后链上：{:?}", p.ops);
    }
    let s = bare();
    let p = plan_add(
        &s,
        &AddIntent {
            name: "c".into(),
            api_key: true,
            cred_file: None,
            make_default: false,
            agent: None,
        },
    )
    .unwrap();
    for n in ["projects", "sessions"] {
        assert!(p.ops.contains(&mk(n)), "{n}：{:?}", p.ops);
        assert!(p.ops.contains(&ln("c", n)), "{n}：{:?}", p.ops);
    }
}

/// 认不得的不链：共享库顶层不在已知共享表里的（`bridge-spawn` · `ssh` · 普通文件（`0644` 与像密钥的 `0600` 各一份）· 锁的临时件，
/// 权限不论）一项都不进共享集；
/// 已知的那一项 `0600` 也照链。号里 cc-monitor 建过的 `bridge-spawn → 共享库/bridge-spawn` ⇒ 对齐与修复都摘掉这条链
/// （链的目标一个字节不动）；号里的 `bridge-spawn` 是实体 ⇒ 不动。
#[test]
fn only_known_shared_names_are_linked_and_old_links_to_unknown_ones_are_dropped() {
    let unknown = [
        ("bridge-spawn", Item::Dir { mode: Some(0o700) }),
        ("ssh", Item::Dir { mode: Some(0o700) }),
        ("x.json", file(0o644)),
        ("token.json", file(0o600)),
        (".oauth_refresh.lock.owner.tmp.1a2b3c4d", file(0o664)),
    ];
    let z = "/h/.cc-monitor/accounts/z";
    let shaped = |own: Item| {
        let mut d = healthy();
        d.entries.insert("bridge-spawn".into(), own);
        let mut s = snap(d);
        for (n, it) in &unknown {
            s.shared.entries.insert((*n).into(), it.clone());
        }
        s.shared.entries.insert("settings.json".into(), file(0o600));
        s
    };
    let s = shaped(link("/h/.claude/bridge-spawn"));
    let items = share_items(&s.shared);
    assert_eq!(
        items,
        [
            "agents",
            "plans",
            "projects",
            "sessions",
            "settings.json",
            "skills"
        ]
    );
    for p in [plan_align(&s).unwrap(), plan_repair(&s).unwrap()] {
        assert!(
            !p.ops
                .iter()
                .any(|o| matches!(o, Op::Link { .. } | Op::Relink { .. })),
            "{:?}",
            p.ops
        );
        assert_eq!(
            p.ops,
            vec![Op::Remove(format!("{z}/bridge-spawn"))],
            "{:?}",
            p.ops
        );
    }
    let s = shaped(Item::Dir { mode: Some(0o700) });
    assert_eq!(plan_align(&s).unwrap(), Plan::default());
}

/// 原子写与编辑器的旁名不进共享集；号里一条 cc-monitor 建的链（`<号>/foo → 共享库/foo`）共享库那头已不在 ⇒ 对齐摘掉它；
/// 指向别处的悬空链 · 号里自己的实体不动。
#[test]
fn side_names_are_not_shared_and_align_drops_its_own_dangling_links() {
    let sides = [
        "settings.json.ccm-backup-1-0",
        ".credentials.json.1.ThreadId(2).0.tmp",
        "settings.json.ccm-swap-1-0.part",
        "x.part",
        "settings.json.ccm-tmp-1-2-3",
        ".settings.json.swp",
        "settings.json~",
    ];
    let mut z = healthy();
    z.entries.insert(
        "foo".into(),
        Item::Link {
            target: "/h/.claude/foo".into(),
            dangling: true,
        },
    );
    z.entries.insert(
        "bar".into(),
        Item::Link {
            target: "/elsewhere/bar".into(),
            dangling: true,
        },
    );
    z.entries.insert("mine".into(), file(0o644));
    let mut s = snap(z);
    for n in sides {
        s.shared.entries.insert(n.into(), file(0o600));
    }
    let items = share_items(&s.shared);
    for n in sides {
        assert!(!items.contains(&n.to_string()), "{n}");
    }
    let p = plan_align(&s).unwrap();
    assert_eq!(
        p.ops,
        vec![Op::Remove("/h/.cc-monitor/accounts/z/foo".into())]
    );
}

/// 号里指向共享库锁文件的旧链（旧版「修复」链过的）：对齐摘掉这条链；号里自己的锁文件 · 指向别处的同名链不动。
#[test]
fn align_drops_old_links_to_the_shared_lock_files() {
    let mut z = healthy();
    z.entries.insert(
        ".oauth_refresh.lock".into(),
        link("/h/.claude/.oauth_refresh.lock"),
    );
    z.entries.insert(
        ".oauth_refresh.lock.owner".into(),
        link("/h/.claude/.oauth_refresh.lock.owner"),
    );
    let p = plan_align(&snap(z)).unwrap();
    assert_eq!(
        p.ops,
        vec![
            Op::Remove("/h/.cc-monitor/accounts/z/.oauth_refresh.lock".into()),
            Op::Remove("/h/.cc-monitor/accounts/z/.oauth_refresh.lock.owner".into()),
        ]
    );
    let mut z = healthy();
    z.entries.insert(
        ".oauth_refresh.lock".into(),
        Item::Dir { mode: Some(0o700) },
    );
    z.entries
        .insert(".oauth_refresh.lock.owner".into(), link("/elsewhere/owner"));
    assert_eq!(plan_align(&snap(z)).unwrap(), Plan::default());
}

/// 对齐种下的空按需目录（共享库里有 `plans`、快照说它是空的）在修复里当作「共享库还没有」：恰好一个号里有实体 ⇒
/// 先摘掉那个空目录、再把那一份挪过去，各号链上；对齐同一快照不挪不摘；共享库那一份不空 ⇒ 不挪，有实体的那个号只提示。
#[test]
fn repair_lifts_the_one_entity_over_the_empty_dir_align_seeded() {
    let acct = |n: &str| format!("/h/.cc-monitor/accounts/{n}");
    let text = r#"{"version":1,"sharedStore":"/h/.claude","accounts":[{"name":"z","email":"","configDir":"/h/.cc-monitor/accounts/z","isDefault":true},{"name":"b","email":"","configDir":"/h/.cc-monitor/accounts/b","isDefault":false}]}"#;
    let mut z = healthy();
    z.entries
        .insert("plans".into(), Item::Dir { mode: Some(0o700) });
    let mut s = snap(z);
    s.manifest_text = Some(text.into());
    s.manifest = Some(Manifest::parse(text));
    s.dirs.insert(acct("b"), healthy());
    s.empty_shared.insert("plans".into());
    let p = plan_repair(&s).unwrap();
    let drop = Op::DropEmpty("/h/.claude/plans".into());
    let moved = Op::Move {
        from: format!("{}/plans", acct("z")),
        to: "/h/.claude/plans".into(),
    };
    let d = p.ops.iter().position(|o| *o == drop);
    let m = p.ops.iter().position(|o| *o == moved);
    assert!(d.is_some() && m > d, "没先摘空目录再挪：{:?}", p.ops);
    let relinked = Op::Link {
        target: "/h/.claude/plans".into(),
        at: format!("{}/plans", acct("z")),
    };
    assert!(p.ops.iter().position(|o| *o == relinked) > m, "{:?}", p.ops);
    let a = plan_align(&s).unwrap();
    assert!(
        !a.ops
            .iter()
            .any(|o| matches!(o, Op::Move { .. } | Op::DropEmpty(_))),
        "{:?}",
        a.ops
    );
    s.empty_shared.clear();
    let p = plan_repair(&s).unwrap();
    assert!(
        !p.ops
            .iter()
            .any(|o| matches!(o, Op::Move { .. } | Op::DropEmpty(_))),
        "{:?}",
        p.ops
    );
    assert!(p.notes.iter().any(|n| n.contains("plans")), "{:?}", p.notes);
}

/// 两个号（z 有 `plans` 实体、b 没有）的修复快照；`seeded` ⇒ 共享库里那份是对齐种的空目录，否则共享库里没有 `plans`。
fn lift_case(seeded: bool) -> Snapshot {
    let text = r#"{"version":1,"sharedStore":"/h/.claude","accounts":[{"name":"z","email":"","configDir":"/h/.cc-monitor/accounts/z","isDefault":true},{"name":"b","email":"","configDir":"/h/.cc-monitor/accounts/b","isDefault":false}]}"#;
    let mut z = healthy();
    z.entries
        .insert("plans".into(), Item::Dir { mode: Some(0o700) });
    let mut s = snap(z);
    s.manifest_text = Some(text.into());
    s.manifest = Some(Manifest::parse(text));
    let mut b = healthy();
    b.entries.remove("plans");
    s.dirs.insert("/h/.cc-monitor/accounts/b".into(), b);
    if seeded {
        s.empty_shared.insert("plans".into());
    } else {
        s.shared.entries.remove("plans");
    }
    s
}

/// 唯一持有者此刻有活会话 ⇒ 修复这一轮不挪它那一份（挪走到链回之间会话会重建一份，计划半路撞「已在」停下）、出一条提示；
/// 共享库里没有那一份 ⇒ 照「两个号以上各有一份」那一支建出来，别的号照常链上；对齐种的空目录不摘。
#[test]
fn repair_does_not_lift_out_of_an_account_with_a_live_session() {
    let z = "/h/.cc-monitor/accounts/z";
    let busy_note = copy_text(
        "beAcctPlan.repair.liftBusy",
        &[("name", "z"), ("item", "plans")],
    );
    for seeded in [true, false] {
        let mut s = lift_case(seeded);
        s.busy.insert(z.into());
        let p = plan_repair(&s).unwrap();
        assert!(
            !p.ops
                .iter()
                .any(|o| matches!(o, Op::Move { .. } | Op::DropEmpty(_))),
            "有活会话还挪（seeded={seeded}）：{:?}",
            p.ops
        );
        assert!(p.notes.contains(&busy_note), "没出提示：{:?}", p.notes);
        let mk = Op::MkDir("/h/.claude/plans".into());
        assert_eq!(p.ops.contains(&mk), !seeded, "{:?}", p.ops);
        let b_linked = Op::Link {
            target: "/h/.claude/plans".into(),
            at: "/h/.cc-monitor/accounts/b/plans".into(),
        };
        assert!(p.ops.contains(&b_linked), "别的号没链上：{:?}", p.ops);
    }
    // 忙的是另一个号 ⇒ 照挪。
    let mut s = lift_case(true);
    s.busy.insert("/h/.cc-monitor/accounts/b".into());
    let p = plan_repair(&s).unwrap();
    assert!(
        p.ops.iter().any(|o| matches!(o, Op::Move { .. })),
        "{:?}",
        p.ops
    );
}

/// 有活会话却认不出是哪个号 ⇒ 当所有号都忙（判不了的不当通过）：不挪。
#[test]
fn repair_does_not_lift_when_a_live_session_has_an_unknown_account() {
    let mut s = lift_case(true);
    s.busy_unknown = true;
    let p = plan_repair(&s).unwrap();
    assert!(
        !p.ops
            .iter()
            .any(|o| matches!(o, Op::Move { .. } | Op::DropEmpty(_))),
        "{:?}",
        p.ops
    );
    assert!(
        p.notes.contains(&copy_text(
            "beAcctPlan.repair.liftBusy",
            &[("name", "z"), ("item", "plans")]
        )),
        "{:?}",
        p.notes
    );
}

/// 活会话 ⇒ 忙的号：活着且有配置目录 ⇒ 进 `busy`（照这一族的 `/` 写法）；活着 · 不是裸起 · 认不出配置目录 ⇒ `busy_unknown`；
/// 死的 · 裸起的（账号 0，没有号目录）不算。
#[test]
fn busy_accounts_come_from_live_sessions_only() {
    use crate::accounts::manage::wire::LiveSession;
    let row = |config_dir: Option<&str>, alive: bool, bare: bool| LiveSession {
        config_dir: config_dir.map(str::to_string),
        alive,
        bare,
    };
    let (busy, unknown) = crate::accounts::manage::wire::busy_of(&[
        row(Some("/h/.cc-monitor/accounts/z"), true, false),
        row(Some("/h/.cc-monitor/accounts/b"), false, false),
        row(None, true, true),
    ]);
    assert_eq!(
        busy.into_iter().collect::<Vec<_>>(),
        vec!["/h/.cc-monitor/accounts/z".to_string()]
    );
    assert!(!unknown);
    let (busy, unknown) = crate::accounts::manage::wire::busy_of(&[row(None, true, false)]);
    assert!(busy.is_empty() && unknown);
}

/// 建一个替身家的号：清单那一号带替身家；布局照替身家的身份 · 共享两张表算，不拿缺省那一家（共享库是它的）的表去链 · 复制；
/// 认不出的家 ⇒ 拒。
#[test]
fn adding_an_account_of_another_family_lays_it_out_by_that_familys_tables() {
    let fake = crate::agents::fake::AGENT_KIND;
    let reg = [
        crate::agents::fake::family_row("stand-in", "CCM_STAND_IN_DIR", "si", true, || None),
        crate::agents::fake::full_row(|| None),
    ];
    let s = snap(healthy());
    let want = AddIntent {
        name: "f".into(),
        api_key: false,
        cred_file: None,
        make_default: false,
        agent: Some(fake.to_string()),
    };
    let p = plan_add_among(&reg, &s, &want).unwrap();
    assert!(
        !p.ops
            .iter()
            .any(|op| matches!(op, Op::Link { .. } | Op::Isolate { .. })),
        "替身家没申报共享项与身份项 ⇒ 不链、不复制：{:?}",
        p.ops
    );
    let m = p.manifest.unwrap();
    assert_eq!(m.find("f").unwrap().agent.as_deref(), Some(fake));
    let nobody = AddIntent {
        agent: Some("nobody".into()),
        ..want
    };
    let e = plan_add_among(&reg, &s, &nobody).unwrap_err();
    assert_eq!(e.code.as_deref(), Some("refused"));
    assert_eq!(
        e.said,
        copy_core::copy_text(
            "beArgv.validate.agentNoAccounts",
            &[("agent", &crate::agents::family_said_among(&reg, "nobody"))]
        ),
        "认不出的家照实说，不把请求里那个码当家名"
    );
    assert!(!e.said.contains("nobody"), "{}", e.said);
}

/// 导入凭据写成那个号那一家声明的凭据文件名（替身家的名与两家都不同）；那一家没声明凭据文件 ⇒ 照实拒，不落成别家的名。
#[test]
fn an_imported_credentials_file_takes_the_name_that_family_declares() {
    let fake = crate::agents::fake::AGENT_KIND;
    let row = crate::agents::fake::full_row(|| None);
    let face = row.accounts.expect("替身家有账号面");
    let creds = face.login.expect("替身家声明了凭据文件").creds_file;
    let unsaid = crate::agents::Adapter {
        kind: "no-login",
        display_name: Some("替身无凭据"),
        accounts: Some(crate::agents::AccountsFace {
            login: None,
            ..face
        }),
        ..crate::agents::fake::full_row(|| None)
    };
    let reg = [row, unsaid];
    let mut s = snap(healthy());
    s.files.insert("/tmp/in.json".into(), file(0o600));
    let want = AddIntent {
        name: "f".into(),
        api_key: false,
        cred_file: Some("/tmp/in.json".into()),
        make_default: false,
        agent: Some(fake.to_string()),
    };
    let p = plan_add_among(&reg, &s, &want).unwrap();
    let to: Vec<&String> = p
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Copy { to, .. } => Some(to),
            _ => None,
        })
        .collect();
    assert_eq!(
        to,
        [&format!("/h/.cc-monitor/accounts/f/{creds}")],
        "{:?}",
        p.ops
    );
    let nobody = AddIntent {
        agent: Some("no-login".into()),
        ..want
    };
    let e = plan_add_among(&reg, &s, &nobody).unwrap_err();
    assert_eq!(
        e.said,
        copy_core::copy_text("beAcctPlan.cred.noCredsFile", &[("agent", "替身无凭据")]),
        "那一句说那一家的叫法，不露 kind"
    );
}

/// 替身家是缺省那一家（共享库是它的）、自己申报了一份身份表与共享表：它的号照这两张表布局 ——
/// 只链它申报的共享项、只从共享库隔离出它申报的身份项；缺省那一家（生产注册表）的两张表一项都不拿来用。
#[test]
fn a_stand_in_familys_account_is_laid_out_by_its_own_identity_and_shared_tables() {
    use crate::agents::{IdentityClass, IdentityRoot};
    let row = crate::agents::fake::family_row("stand-in", "CCM_STAND_IN_DIR", "si", true, || None);
    let face = row.accounts.expect("替身家有账号面");
    let stand_in = crate::agents::Adapter {
        accounts: Some(crate::agents::AccountsFace {
            identity: &[(
                "si-state.json",
                IdentityRoot::ConfigDir,
                IdentityClass::State,
            )],
            shared: &["plans"],
            ..face
        }),
        ..row
    };
    let reg = [stand_in, crate::agents::fake::full_row(|| None)];
    let mut s = snap(healthy());
    s.shared.entries.insert("si-state.json".into(), file(0o644));
    let want = AddIntent {
        name: "f".into(),
        api_key: false,
        cred_file: None,
        make_default: false,
        agent: None,
    };
    let p = plan_add_among(&reg, &s, &want).unwrap();
    let linked: Vec<&String> = p
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Link { at, .. } => Some(at),
            _ => None,
        })
        .collect();
    assert_eq!(
        linked,
        [&"/h/.cc-monitor/accounts/f/plans".to_string()],
        "{:?}",
        p.ops
    );
    let isolated: Vec<&String> = p
        .ops
        .iter()
        .filter_map(|op| match op {
            Op::Isolate { at, .. } => Some(at),
            _ => None,
        })
        .collect();
    assert_eq!(
        isolated,
        [&"/h/.cc-monitor/accounts/f/si-state.json".to_string()],
        "{:?}",
        p.ops
    );
    assert_eq!(
        p.manifest.unwrap().find("f").unwrap().agent,
        None,
        "缺省那一家的号不补那一格"
    );
}

/// ★ 「修复」盖住「对齐」的每一步：核对不再顺手补链，补链那一半交给常驻起来时那一次与人点的「修复」。
/// 同一份快照上，对齐要建的按需目录修复也建（或把恰好一个号的那份挪进共享库），对齐补的每条链修复也补，对齐摘的每条旧链修复也摘。
#[test]
fn repair_covers_every_step_align_would_take() {
    let acct = |n: &str| format!("/h/.cc-monitor/accounts/{n}");
    let text = r#"{"version":1,"sharedStore":"/h/.claude","accounts":[{"name":"z","email":"","configDir":"/h/.cc-monitor/accounts/z","isDefault":true},{"name":"b","email":"","configDir":"/h/.cc-monitor/accounts/b","isDefault":false}]}"#;
    let two = |z: DirState, b: DirState| {
        let mut s = snap(z);
        s.manifest_text = Some(text.into());
        s.manifest = Some(Manifest::parse(text));
        s.dirs.insert(acct("b"), b);
        s.shared.entries.remove("agents");
        s.shared.entries.remove("plans");
        s.shared.entries.insert("history.jsonl".into(), file(0o600));
        s
    };
    let bare = || {
        let mut d = healthy();
        d.entries.remove("agents");
        d.entries.remove("plans");
        d.entries.remove("skills");
        d
    };
    let with = |n: &str| {
        let mut d = bare();
        d.entries.insert(n.into(), Item::Dir { mode: Some(0o700) });
        d
    };
    let stale = || {
        let mut d = bare();
        d.entries.insert(
            ".oauth_refresh.lock".into(),
            link("/h/.claude/.oauth_refresh.lock"),
        );
        d.entries.insert(
            "foo".into(),
            Item::Link {
                target: "/h/.claude/foo".into(),
                dangling: true,
            },
        );
        d
    };
    let cases = [
        ("两个号都缺", two(bare(), bare())),
        ("一个号有 plans 实体", two(with("plans"), bare())),
        ("两个号各有 agents", two(with("agents"), with("agents"))),
        ("号里留着旧链", two(stale(), bare())),
    ];
    for (tag, s) in &cases {
        let align = plan_align(s).unwrap();
        assert!(!align.ops.is_empty(), "{tag}：夹具没让对齐有事可做");
        let repair = plan_repair(s).unwrap();
        for op in &align.ops {
            let covered = match op {
                Op::MkDir(at) => repair.ops.iter().any(|r| match r {
                    Op::MkDir(x) => x == at,
                    Op::Move { to, .. } => to == at,
                    _ => false,
                }),
                Op::Link { .. } | Op::Remove(_) => repair.ops.contains(op),
                other => panic!("{tag}：对齐出了预料之外的一步 {other:?}"),
            };
            assert!(covered, "{tag}：对齐的 {op:?} 修复里没有：{:?}", repair.ops);
        }
    }
}
