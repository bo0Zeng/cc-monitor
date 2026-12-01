//! 远端各台的状态表：那台常驻流的那一轮（`control/feeds.rs` 记的）→ 推出去的那一份就是 `deploy::machine::product` 出的成品；机器表关了「连接这台」⇒ 推一份停用；
//! 成品形状与跨语言金样逐格相等（界面那一侧读同一份）。

use super::*;
use cmd_wire::attach::Relation;
use cmd_wire::machine::{Blocker, MachineFix, MachineStateKind, RoundProblem, Why};

/// 订那条通道、等到名字是 `machine` 的那一件（别的判据也在往同一条里推）。
fn next_of(rx: &mut tokio::sync::broadcast::Receiver<Moved>, machine: &str) -> MachineState {
    loop {
        match rx.try_recv() {
            Ok(m) if m.machine == machine => return m.state,
            Ok(_) | Err(tokio::sync::broadcast::error::TryRecvError::Lagged(_)) => {}
            Err(e) => panic!("{machine} 那一份没推出来：{e:?}"),
        }
    }
}

#[test]
fn a_round_noted_is_pushed_as_the_product() {
    let mut rx = changes().subscribe();
    let got = note_in(
        &[("ms-round".to_string(), true)],
        &Links::new(),
        "ms-round",
        Fact::Round {
            round: Round::Down {
                problem: RoundProblem {
                    said: "拨号没成".into(),
                    raw: String::new(),
                    detail: String::new(),
                    why: Some(Why::Auth),
                    seen_key: None,
                    expected_key: None,
                },
                blocker: None,
            },
            version: Some("9.9.9".into()),
        },
    );
    let mut e = Entry::default();
    fold(
        &mut e,
        Fact::Round {
            round: Round::Down {
                problem: RoundProblem {
                    said: "拨号没成".into(),
                    raw: String::new(),
                    detail: String::new(),
                    why: Some(Why::Auth),
                    seen_key: None,
                    expected_key: None,
                },
                blocker: None,
            },
            version: Some("9.9.9".into()),
        },
    );
    let want = product(&e, "ms-round", true, true);
    assert_eq!(got, want, "回包不是那一份成品");
    assert_eq!(next_of(&mut rx, "ms-round"), want, "推出去的不是那一份成品");
}

#[test]
fn turning_connect_off_pushes_a_disabled_row_with_connect() {
    let mut rx = changes().subscribe();
    note_in(
        &[("ms-off".to_string(), true)],
        &Links::new(),
        "ms-off",
        Fact::Round {
            round: Round::Up {
                relation: Relation::Same,
                differs: vec![],
            },
            version: Some("9.9.9".into()),
        },
    );
    assert_eq!(next_of(&mut rx, "ms-off").state, MachineStateKind::Up);
    table_moved_in(&[("ms-off".to_string(), false)], &Links::new());
    let p = next_of(&mut rx, "ms-off");
    assert_eq!(
        (p.state, p.fixes.iter().map(|f| f.fix).collect::<Vec<_>>()),
        (MachineStateKind::Disabled, vec![MachineFix::Connect])
    );
}

#[test]
fn a_machine_dropped_from_the_table_is_forgotten() {
    note_in(
        &[("ms-gone".to_string(), true)],
        &Links::new(),
        "ms-gone",
        Fact::Round {
            round: Round::Connecting,
            version: Some("9.9.9".into()),
        },
    );
    table_moved_in(&[], &Links::new());
    assert_eq!(
        read_in(&[("ms-gone".to_string(), true)], &Links::new())["ms-gone"].state,
        MachineStateKind::Unknown,
        "表里拿掉的那台还留着上一份"
    );
}

/// 金样：每一形由生产函数现产，与 `tests/__fixtures__/machine-state.golden.json` 逐字相等；
/// 界面那一侧（`tests/frontend/ui/settings/machine-state.vitest.ts`）读同一份逐形解码、逐形画；本机那一形由壳的判据现产比同一格。
#[test]
fn the_product_matches_the_cross_language_golden() {
    let problem = |why| RoundProblem {
        said: "拨号没成".into(),
        raw: String::new(),
        detail: "命令：dial\n原话：raw words".into(),
        why,
        seen_key: Some("SHA256:new".into()),
        expected_key: Some("SHA256:old".into()),
    };
    let round = |round| Fact::Round {
        round,
        version: Some("<ver>".into()),
    };
    let up = |relation| {
        round(Round::Up {
            relation,
            differs: vec![],
        })
    };
    let down = |why| {
        round(Round::Down {
            problem: problem(why),
            blocker: None,
        })
    };
    let cases: Vec<(&str, Option<Fact>, bool)> = vec![
        ("连着", Some(up(Relation::Same)), true),
        ("正在连", Some(round(Round::Connecting)), true),
        (
            "正在装",
            Some(Fact::Step(deploy::Step::Place { updating: false })),
            true,
        ),
        (
            "正在更新",
            Some(Fact::Step(deploy::Step::Place { updating: true })),
            true,
        ),
        ("密钥被拒", Some(down(Some(Why::Auth))), true),
        ("无应答", Some(down(Some(Why::Timeout))), true),
        ("指纹变了", Some(down(Some(Why::HostKey))), true),
        ("要更新", Some(up(Relation::Older)), true),
        ("较新", Some(up(Relation::Newer)), true),
        ("版本不可比", Some(up(Relation::Incomparable)), true),
        (
            "不是 Unix",
            Some(round(Round::Down {
                problem: problem(None),
                blocker: Some(Blocker::NotUnix),
            })),
            true,
        ),
        ("要密码", Some(down(Some(Why::Password))), true),
        ("停用", None, false),
    ];
    let mut out = Vec::new();
    for (name, fact, enabled) in cases {
        let mut e = Entry::default();
        if let Some(f) = fact {
            fold(&mut e, f);
        }
        out.push(
            serde_json::json!({ "name": name, "machine": product(&e, "gpu-01", enabled, true) }),
        );
    }
    let golden = serde_json::json!({
        "说明": [
            "设置窗机器列表 / 卡头那一格的成品（本机后端 `changed {machine}` 的 body 与 `machine-read`，本机远端同一份）的跨语言金样。",
            "Rust：tests/backend/control/machine_state_tests.rs 按 name 走生产函数现产，逐字相等。",
            "TS：tests/frontend/ui/settings/machine-state.vitest.ts 读同一份，逐形严格解码、逐形画出那一句与修法。",
            "机器名 · 版本号 · 原因码是结构夹具，不取自任何真机；version 写成占位 <ver>。"
        ],
        "cases": out,
    });
    let text = serde_json::to_string_pretty(&golden).unwrap() + "\n";
    crate::golden::assert_golden(
        "tests/__fixtures__/machine-state.golden.json",
        &text,
        "机器状态成品与金样对不上",
    );
}

/// 这份二进制所在那台的系统名：与远端部署收了记进成品的同一个词（`deploy_contract::Os::label`）。
fn this_os() -> String {
    deploy_contract::Key::this_machine()
        .expect("这份二进制所在的系统不在表 A 里")
        .os
        .label()
        .to_string()
}

/// ★ 本机那一行带系统名（与远端同一格 `os`）：界面机器页只照成品写系统，不再自己抄一张系统名表。
#[test]
fn the_local_row_names_its_os() {
    let got = read_in(&[], &Links::new());
    let local = got
        .get(cmd_wire::machine::LOCAL)
        .expect("机器状态里没有本机那一行");
    assert_eq!(local.os, Some(this_os()), "本机那一行没带系统名");
}

/// 本机就是一台远端：本机后端在答 ⇒ 它自己那一行（键 `<local>`）由它出，与远端各台同一份成品，名字在这里取一次；
/// 机器表里没有它，也照样带出。
#[test]
fn the_local_row_comes_from_this_backend() {
    // 版本号由叶子（二进制入口）交进来；测试二进制没有那个入口，照它那样交一次。
    crate::common::id::set_version(Box::leak(shipped_version().into_boxed_str()));
    let got = read_in(&[("ms-local-peer".to_string(), true)], &Links::new());
    let local = got
        .get(cmd_wire::machine::LOCAL)
        .expect("机器状态里没有本机那一行");
    let mut e = Entry::default();
    fold(
        &mut e,
        Fact::Round {
            round: Round::Up {
                relation: Relation::Same,
                differs: vec![],
            },
            version: Some(shipped_version()),
        },
    );
    fold(
        &mut e,
        Fact::Deployed {
            os: Some(this_os()),
        },
    );
    let want = product(&e, &copy_core::local_machine(), true, true);
    assert_eq!(
        local.version,
        Some(shipped_version()),
        "本机那一行的版本号不是这份二进制出自的那一版"
    );
    assert_eq!(local, &want);
    assert_eq!(local.state, MachineStateKind::Up);
    assert!(got.contains_key("ms-local-peer"), "远端那台被挤掉了");
}

/// ★ A2-17-6-2：首屏那一句照表里各台 ＋ 本机那一行合（本机在答就算报完了）；那台报完了 ⇒ 不再说它还在连；
/// 每推一台的成品，那一刻的这一句跟着走（`changed {machine}` 帧里那一格，`machine-read` 回包同一份）。
#[test]
fn the_empty_line_is_over_the_table_and_the_local_row() {
    let hosts = [("ms-empty".to_string(), true)];
    let up = || Fact::Round {
        round: Round::Up {
            relation: Relation::Same,
            differs: vec![],
        },
        version: Some("9.9.9".into()),
    };
    // 照一张自己的表算：进程里那一张别的判据在并行改（`table_moved_in` 会摘掉不在它那张机器表里的）。
    let mut t = BTreeMap::new();
    fold(t.entry("ms-empty".to_string()).or_default(), up());
    let local = copy_core::local_machine();
    assert_eq!(
        fleet_over(&t, &hosts, &Links::new()),
        cmd_wire::machine::FleetLines {
            line: copy_core::copy_text("beEmpty.line.some", &[("names", &local)]),
            hint: copy_core::copy_text("beEmpty.hint.pending", &[("names", "ms-empty")]),
            count: copy_core::copy_text("machineList.count.all", &[("n", "2")]),
            all_listed: false,
        }
    );
    fold(t.entry("ms-empty".to_string()).or_default(), Fact::Listed);
    let done = fleet_over(&t, &hosts, &Links::new());
    assert_eq!(done.line, copy_core::copy_text("beEmpty.line.none", &[]));
    assert!(done.all_listed, "本机 ＋ 表里那台都报完了");
}

/// ★ 各台那几句变没变只在推的这一侧判一次：头一推带上；同一张表再推 ⇒ 不带；表变了、句子跟着变 ⇒ 再带新的那几句。
#[test]
fn the_fleet_lines_ride_a_push_only_when_they_changed() {
    let hosts = [("ms-fleet".to_string(), true)];
    let was = Mutex::new(None);
    let mut t = BTreeMap::new();
    fold(
        t.entry("ms-fleet".to_string()).or_default(),
        Fact::Round {
            round: Round::Up {
                relation: Relation::Same,
                differs: vec![],
            },
            version: Some("9.9.9".into()),
        },
    );
    let first = fleet_moved(&was, &t, &hosts, &Links::new());
    assert_eq!(
        first,
        Some(fleet_over(&t, &hosts, &Links::new())),
        "头一推带上"
    );
    assert_eq!(
        fleet_moved(&was, &t, &hosts, &Links::new()),
        None,
        "没变 ⇒ 不带"
    );
    fold(t.entry("ms-fleet".to_string()).or_default(), Fact::Listed);
    let after = fleet_moved(&was, &t, &hosts, &Links::new()).expect("报完了 ⇒ 句子变了、带新的");
    assert!(after.all_listed);
    assert_eq!(fleet_moved(&was, &t, &hosts, &Links::new()), None);
}

/// ★ 每台的成品变了才推：重推（机器表改了 · 池里成员动一笔，都走这一口）连着两次、中间什么都没变 ⇒ 第二次一帧都不推；
/// 一台的「连不连」变了 ⇒ 只推那一台；表里去掉又加回来的那台 ⇒ 当新的推；收一件事实推过一台（记下）之后紧接着重推、那台没变 ⇒ 不再推它。
/// 照一张自己的表与自己的「上次推出去的」算（进程里那几份别的判据在并行改）。
#[test]
fn a_repush_sends_only_the_machines_whose_product_changed() {
    let was = Mutex::new(BTreeMap::new());
    let fleet_was = Mutex::new(None);
    let mut t = BTreeMap::new();
    fold(
        t.entry("ms-a".to_string()).or_default(),
        Fact::Round {
            round: Round::Up {
                relation: Relation::Same,
                differs: vec![],
            },
            version: Some("9.9.9".into()),
        },
    );
    let names = |v: &[Moved]| v.iter().map(|m| m.machine.clone()).collect::<Vec<_>>();
    let on = |a: bool, b: bool| [("ms-a".to_string(), a), ("ms-b".to_string(), b)];
    let first = moved_since(&was, &fleet_was, &t, &on(true, true), &Links::new());
    assert_eq!(names(&first), ["ms-a", "ms-b"], "头一推每台都推");
    assert!(first[1].fleet.is_some(), "各台那几句随最后一推带上");
    assert!(
        moved_since(&was, &fleet_was, &t, &on(true, true), &Links::new()).is_empty(),
        "什么都没变 ⇒ 一帧都不推"
    );
    let off = moved_since(&was, &fleet_was, &t, &on(true, false), &Links::new());
    assert_eq!(names(&off), ["ms-b"], "只推连不连变了的那一台");
    assert_eq!(off[0].state.state, MachineStateKind::Disabled);
    let hosts_b = [("ms-b".to_string(), false)];
    moved_since(&was, &fleet_was, &t, &hosts_b, &Links::new());
    let back = moved_since(&was, &fleet_was, &t, &on(true, false), &Links::new());
    assert_eq!(names(&back), ["ms-a"], "去掉又加回来的那台当新的推");
    fold(t.get_mut("ms-a").unwrap(), Fact::Listed);
    let hosts = on(true, false);
    let noted = product_in(&t["ms-a"], "ms-a", true, &Links::new());
    remember(&was, "ms-a", &noted);
    let after = moved_since(&was, &fleet_was, &t, &hosts, &Links::new());
    assert!(
        !names(&after).contains(&"ms-a".to_string()),
        "收事实那一推记下了，紧接着重推不再推它：{:?}",
        names(&after)
    );
    let empty_was = Mutex::new(None);
    assert!(moved_since(&was, &empty_was, &t, &[], &Links::new()).is_empty());
    assert_eq!(
        *empty_was.lock().unwrap(),
        None,
        "表里一台都没有 ⇒ 各台那几句不判（判了就记成推过了，那一帧却没处带）"
    );
}

/// 这棵树要发的那一版：仓根 `package.json` 的 `version`（发版改的就是它）。
fn shipped_version() -> String {
    let v: serde_json::Value = serde_json::from_str(include_str!("../../../package.json"))
        .expect("仓根 package.json 读不成");
    v["version"]
        .as_str()
        .expect("package.json 没有 version")
        .to_string()
}

/// ★ 到那台怎么连过去的进它的成品：收事实推的那一帧 · 表动了推的那一帧 · `machine-read` 都带同一份 `route`，
/// 每条连接那一句进复制详情；别的台不带；本机那一行没有。
#[test]
fn the_product_carries_how_that_machine_is_reached() {
    let way = ssh_dial::pool::Way {
        route: Some("经跳板（夹具）".into()),
        hops: vec!["那一句（夹具）".into()],
    };
    let links: Links = [("ms-linked".to_string(), way.clone())]
        .into_iter()
        .collect();
    let hosts = [
        ("ms-linked".to_string(), true),
        ("ms-unlinked".to_string(), true),
    ];
    let route = Some("经跳板（夹具）".to_string());
    let mut rx = changes().subscribe();
    let noted = note_in(
        &hosts,
        &links,
        "ms-linked",
        Fact::Round {
            round: Round::Connecting,
            version: None,
        },
    );
    assert_eq!(noted.route, route, "收事实回的成品没带 route");
    assert!(
        noted
            .detail
            .as_deref()
            .is_some_and(|d| d.contains("那一句（夹具）")),
        "每条连接那一句没进复制详情：{:?}",
        noted.detail
    );
    assert_eq!(next_of(&mut rx, "ms-linked").route, route);
    // 表动了推的那一帧（成品变了才推：换一条路过去）。
    let moved_way = ssh_dial::pool::Way {
        route: Some("经另一个跳板（夹具）".into()),
        hops: way.hops.clone(),
    };
    let moved: Links = [("ms-linked".to_string(), moved_way)].into_iter().collect();
    table_moved_in(&hosts, &moved);
    assert_eq!(
        next_of(&mut rx, "ms-linked").route.as_deref(),
        Some("经另一个跳板（夹具）"),
        "表动了推的那一帧没带 route"
    );
    assert_eq!(next_of(&mut rx, "ms-unlinked").route, None);
    let read = read_in(&hosts, &links);
    assert_eq!(read["ms-linked"].route, route);
    assert_eq!(read["ms-unlinked"].route, None, "没连接的那台不该带");
    assert_eq!(read["ms-unlinked"].detail, None);
    assert_eq!(read[cmd_wire::machine::LOCAL].route, None, "本机不经 SSH");
    let wire = serde_json::to_value(&read["ms-unlinked"]).expect("成品写不出");
    assert!(wire.get("route").is_none(), "直连 ⇒ 线上省略那一格");
    assert!(
        wire.get("links").is_none(),
        "每条连接不再上线（只进复制详情）"
    );
}

/// ★ 中转去上游那一跳归本机（连接表里键 `<local>` 那一项）：本机那一行的复制详情末尾带「连接：」那一段，
/// `machine-read` 与首屏那一句算的是同一份本机成品；连接表里没有它 ⇒ 本机没有这一段。
#[test]
fn the_local_row_carries_the_relay_hop_in_its_detail() {
    let way = ssh_dial::pool::Way {
        route: None,
        hops: vec!["中转那一句（夹具）".into()],
    };
    let links: Links = [(cmd_wire::machine::LOCAL.to_string(), way)]
        .into_iter()
        .collect();
    let read = read_in(&[], &links);
    let local = &read[cmd_wire::machine::LOCAL];
    assert!(
        local
            .detail
            .as_deref()
            .is_some_and(|d| d.contains("中转那一句（夹具）")),
        "中转那一跳没进本机那一行的复制详情：{:?}",
        local.detail
    );
    assert_eq!(local.route, None, "本机不另起「怎么连过去的」");
    assert_eq!(
        read_in(&[], &Links::new())[cmd_wire::machine::LOCAL].detail,
        None
    );
}

/// ★ 池里成员动了一笔 ⇒ 推一遍；发端收了 ⇒ 跟的那一路收工（不空转）。
#[tokio::test]
async fn a_pool_move_repushes_and_the_follower_ends_with_the_pool() {
    static PUSHED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    fn push() {
        PUSHED.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }
    let (tx, rx) = tokio::sync::watch::channel(0u64);
    let run = tokio::spawn(follow(rx, push));
    tx.send_modify(|n| *n += 1);
    let waited = tokio::time::timeout(guard_core::wall::CEILING, async {
        while PUSHED.load(std::sync::atomic::Ordering::SeqCst) == 0 {
            tokio::task::yield_now().await;
        }
    })
    .await;
    assert!(waited.is_ok(), "成员动了一笔，没推");
    drop(tx);
    let ended = tokio::time::timeout(guard_core::wall::CEILING, run).await;
    assert!(ended.is_ok(), "池没了，跟的那一路还在等");
    assert_eq!(
        PUSHED.load(std::sync::atomic::Ordering::SeqCst),
        1,
        "动一笔只推一遍"
    );
}
