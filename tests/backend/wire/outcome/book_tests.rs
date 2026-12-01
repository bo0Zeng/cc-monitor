//! 结局簿：同号再交原样回、不再做第二遍 · 说了没做成的照新的一趟 · 什么都没说就落地（panic · 撤掉）读成断在半路 ·
//! 正攥着的回在做 · 坏编号一个字节不写 · 两个编号落进同一格不认 · 过了保留期的清掉 · `ask` 四态。沙箱数据目录里演，时刻注入。

use super::*;
use std::path::Path;

const T0: i64 = 1_800_000_000_000;
/// 判据里交的入参（摘要只看它的 JSON）。
const REQ: &str = "the same request";

fn own(d: &Path) -> Own {
    let at = d.display().to_string();
    Own::issue_with(&|k| (k == "CCM_DATA_DIR").then(|| at.clone()))
}

/// 每条判据一个命令名：进程内那张「上次清的」表按命令名分，判据并行跑互不碰。
fn fresh(own: &Own, cmd: &str, key: &str, now: i64) -> Run {
    match enter::<serde_json::Value>(own, cmd, key, &REQ, now).expect("进门") {
        Entered::Fresh(r) => r,
        other => panic!("{cmd} {key} 该是没见过，得 {other:?}"),
    }
}

/// 那一格的目录。
fn slot_of(own: &Own, cmd: &str, key: &str) -> OwnPath {
    cmd_dir(own, cmd, true)
        .and_then(|d| d.join(key))
        .expect("格的路径")
}

#[test]
fn the_same_key_twice_replays_the_first_reply_and_does_not_run_again() {
    let d = test_home::scratch("outcome-replay");
    let o = own(&d);
    let run = fresh(&o, "t-replay", "k1", T0);
    run.done(&serde_json::json!({"id": "m1", "n": 1}), T0)
        .expect("记下");
    match enter::<serde_json::Value>(&o, "t-replay", "k1", &REQ, T0 + 5).expect("再进") {
        Entered::Replay(v) => assert_eq!(v, serde_json::json!({"id": "m1", "n": 1})),
        other => panic!("同号再交该原样回那一份，得 {other:?}"),
    }
}

#[test]
fn a_run_that_failed_is_unseen_again() {
    let d = test_home::scratch("outcome-failed");
    let o = own(&d);
    fresh(&o, "t-failed", "k1", T0).failed();
    assert_eq!(ask(&o, "t-failed", "k1", T0).expect("问"), Asked::Unseen);
    fresh(&o, "t-failed", "k1", T0 + 1).failed();
}

#[test]
fn a_run_dropped_without_a_word_reads_as_cut() {
    let d = test_home::scratch("outcome-dropped");
    let o = own(&d);
    // 处理器那一趟被撤掉（future 落地）：做没做说不清。
    drop(fresh(&o, "t-dropped", "k1", T0));
    assert_eq!(ask(&o, "t-dropped", "k1", T0 + 1).expect("问"), Asked::Cut);
    assert!(matches!(
        enter::<serde_json::Value>(&o, "t-dropped", "k1", &REQ, T0 + 2).expect("再进"),
        Entered::Cut(_)
    ));
}

#[test]
fn a_run_dropped_while_panicking_reads_as_cut() {
    let d = test_home::scratch("outcome-cut");
    let o = own(&d);
    let o2 = o.clone();
    let died = std::thread::spawn(move || {
        let _run = fresh(&o2, "t-cut", "k1", T0);
        panic!("跑到一半进程没了");
    })
    .join();
    assert!(died.is_err());
    assert_eq!(ask(&o, "t-cut", "k1", T0 + 1).expect("问"), Asked::Cut);
    assert!(matches!(
        enter::<serde_json::Value>(&o, "t-cut", "k1", &REQ, T0 + 2).expect("再进"),
        Entered::Cut(_)
    ));
}

#[test]
fn a_cut_slot_past_its_keep_runs_again() {
    let d = test_home::scratch("outcome-cut-keep");
    let o = own(&d);
    drop(fresh(&o, "t-cut-keep", "k1", T0));
    assert_eq!(
        ask(&o, "t-cut-keep", "k1", T0 + SEEN_KEEP_MS).expect("问"),
        Asked::Cut
    );
    assert!(matches!(
        enter::<serde_json::Value>(&o, "t-cut-keep", "k1", &REQ, T0 + SEEN_KEEP_MS).expect("再进"),
        Entered::Cut(_)
    ));
    assert_eq!(
        ask(&o, "t-cut-keep", "k1", T0 + SEEN_KEEP_MS + 1).expect("问"),
        Asked::Unseen
    );
    fresh(&o, "t-cut-keep", "k1", T0 + SEEN_KEEP_MS + 1).failed();
}

#[test]
fn done_that_cannot_serialize_says_so_and_leaves_the_slot_cut() {
    let d = test_home::scratch("outcome-unrecorded");
    let o = own(&d);
    // 键不是字符串的表写不成 JSON。
    let unwritable: std::collections::BTreeMap<(i32, i32), i32> = [((1, 2), 3)].into();
    let run = fresh(&o, "t-unrecorded", "k1", T0);
    assert!(run.done(&unwritable, T0).is_err(), "记不上要照实交回");
    assert!(matches!(
        enter::<serde_json::Value>(&o, "t-unrecorded", "k1", &REQ, T0 + 1).expect("再进"),
        Entered::Cut(_)
    ));
}

#[cfg(unix)]
#[test]
fn done_that_cannot_write_the_slot_says_so_and_leaves_it_cut() {
    let d = test_home::scratch("outcome-unwritable");
    let o = own(&d);
    let run = fresh(&o, "t-unwritable", "k1", T0);
    let slot = slot_of(&o, "t-unwritable", "k1");
    // 那一格的目录写不进（原子写的旁名建不出来）。
    test_home::set_dir_mode(slot.as_path(), 0o500);
    let r = run.done(&1, T0);
    test_home::set_dir_mode(slot.as_path(), 0o700);
    assert!(r.is_err(), "盘上记不上要照实交回");
    assert!(matches!(
        enter::<serde_json::Value>(&o, "t-unwritable", "k1", &REQ, T0 + 1).expect("再进"),
        Entered::Cut(_)
    ));
}

#[test]
fn a_key_held_by_a_running_run_is_doing_and_other_keys_do_not_wait() {
    let d = test_home::scratch("outcome-doing");
    let o = own(&d);
    let first = fresh(&o, "t-doing", "k1", T0);
    assert!(matches!(
        enter::<serde_json::Value>(&o, "t-doing", "k1", &REQ, T0).expect("再进"),
        Entered::Doing
    ));
    assert_eq!(ask(&o, "t-doing", "k1", T0).expect("问"), Asked::Doing);
    let other = fresh(&o, "t-doing", "k2", T0);
    other.done(&1, T0).expect("记下");
    first.done(&2, T0).expect("记下");
    assert!(matches!(
        enter::<i64>(&o, "t-doing", "k1", &REQ, T0).expect("再进"),
        Entered::Replay(2)
    ));
}

#[test]
fn a_bad_key_or_command_name_is_bad_key_and_writes_nothing() {
    let d = test_home::scratch("outcome-bad");
    let o = own(&d);
    for (cmd, key) in [
        ("t-bad", ""),
        ("t-bad", ".hidden"),
        ("t-bad", "trailing."),
        ("t-bad", "a/b"),
        ("t-bad", "../x"),
        ("t-bad", &"k".repeat(97)),
        ("T-Bad", "k1"),
        ("t/bad", "k1"),
    ] {
        let e = enter::<serde_json::Value>(&o, cmd, key, &REQ, T0).expect_err("坏的拒");
        assert_eq!(e.code.as_deref(), Some("bad_key"), "{cmd} {key}");
        assert_eq!(
            ask(&o, cmd, key, T0).expect_err("坏的拒").code.as_deref(),
            Some("bad_key")
        );
    }
    assert!(
        crate::platform::fs::Ro::read_dir(&d).map_or(true, |mut rd| rd.next().is_none()),
        "坏编号不许在数据目录里落一个字节"
    );
    assert!(key_ok("0f3c2a1e-1111-2222-3333-444455556666"));
    assert!(key_ok("msg_1.a"));
}

#[test]
fn a_slot_that_records_another_key_is_not_taken_for_this_one() {
    let d = test_home::scratch("outcome-collide");
    let o = own(&d);
    // 大小写不分的盘上 `Key-a` 与 `key-a` 落进同一格：这里把那一格写成记着 `Key-a` 来演。
    let slot = slot_of(&o, "t-collide", "key-a");
    o.ensure_dir(&slot).expect("建格");
    let held = o.lock(&slot).expect("攥");
    let other = Entry {
        key: "Key-a".into(),
        digest: digest_of(&REQ).expect("摘要"),
        at_ms: T0,
        reply: Some(serde_json::json!(1)),
    };
    ENTRY
        .write_named(&o, &slot, ENTRY_NAME, &held, &other)
        .expect("写");
    drop(held);
    let e = enter::<serde_json::Value>(&o, "t-collide", "key-a", &REQ, T0 + 1).expect_err("不认");
    assert_eq!(e.code.as_deref(), Some("bad_key"));
    let e = ask(&o, "t-collide", "key-a", T0 + 1).expect_err("不认");
    assert_eq!(e.code.as_deref(), Some("bad_key"));
}

#[test]
fn an_outcome_is_kept_for_exactly_keep_ms() {
    let d = test_home::scratch("outcome-keep");
    let o = own(&d);
    fresh(&o, "t-keep", "k1", T0).done(&1, T0).expect("记下");
    assert_eq!(
        ask(&o, "t-keep", "k1", T0 + SEEN_KEEP_MS).expect("问"),
        Asked::Done {
            reply: serde_json::json!(1),
            at_ms: T0
        },
        "记下那一刻起满保留期那一毫秒还记着"
    );
    assert!(matches!(
        enter::<i64>(&o, "t-keep", "k1", &REQ, T0 + SEEN_KEEP_MS).expect("再进"),
        Entered::Replay(1)
    ));
    assert_eq!(
        ask(&o, "t-keep", "k1", T0 + SEEN_KEEP_MS + 1).expect("问"),
        Asked::Unseen
    );
    fresh(&o, "t-keep", "k1", T0 + SEEN_KEEP_MS + 1).failed();
}

#[test]
fn done_sweeps_expired_slots_of_the_same_command_at_most_once_an_hour() {
    let d = test_home::scratch("outcome-sweep");
    let o = own(&d);
    let slot = |key: &str| d.join(DIR).join("t-sweep").join(key);
    let there = |key: &str| crate::platform::fs::Ro::metadata(slot(key)).is_ok();
    // 头一回 done 在这个进程里清过一次（那时都没过期）。
    fresh(&o, "t-sweep", "old", T0).done(&1, T0).expect("记下");
    fresh(&o, "t-sweep", "young", T0 + SEEN_KEEP_MS / 2)
        .done(&2, T0 + SEEN_KEEP_MS / 2)
        .expect("记下");
    let held = fresh(&o, "t-sweep", "held", T0);
    let late = T0 + SEEN_KEEP_MS + 10;
    fresh(&o, "t-sweep", "n1", T0 + 20)
        .done(&3, late)
        .expect("记下");
    // 这一回 done 清过：old 过期 ⇒ 没了；young 没过期 ⇒ 在；held 正被攥着 ⇒ 在。
    assert!(!there("old"), "过了保留期的那一格该清掉");
    assert!(there("young"), "没过保留期的留着");
    assert!(there("held"), "正被攥着的不碰");
    // 一小时内再记一份：新过期的那一格不清。
    fresh(&o, "t-sweep", "old2", T0 + 1)
        .done(&4, T0 + 1)
        .expect("记下");
    fresh(&o, "t-sweep", "n2", late)
        .done(&5, late + SWEEP_EVERY_MS - 1)
        .expect("记下");
    assert!(there("old2"), "同一条命令一小时最多清一回");
    fresh(&o, "t-sweep", "n3", late)
        .done(&6, late + SWEEP_EVERY_MS)
        .expect("记下");
    assert!(!there("old2"), "过了一小时再记一份 ⇒ 清");
    held.failed();
}

#[test]
fn ask_tells_done_unseen_doing_and_cut() {
    let d = test_home::scratch("outcome-ask");
    let o = own(&d);
    assert_eq!(ask(&o, "t-ask", "never", T0).expect("问"), Asked::Unseen);
    fresh(&o, "t-ask", "done", T0)
        .done(&serde_json::json!({"ok": true}), T0 + 3)
        .expect("记下");
    assert_eq!(
        ask(&o, "t-ask", "done", T0 + 4).expect("问"),
        Asked::Done {
            reply: serde_json::json!({"ok": true}),
            at_ms: T0 + 3
        }
    );
    let running = fresh(&o, "t-ask", "running", T0);
    assert_eq!(ask(&o, "t-ask", "running", T0).expect("问"), Asked::Doing);
    drop(running);
    assert_eq!(ask(&o, "t-ask", "running", T0 + 1).expect("问"), Asked::Cut);
}

#[test]
fn ask_does_not_make_a_directory_for_a_command_never_recorded() {
    let d = test_home::scratch("outcome-ask-ro");
    let o = own(&d);
    assert_eq!(ask(&o, "t-never", "k1", T0).expect("问"), Asked::Unseen);
    assert!(
        crate::platform::fs::Ro::read_dir(&d).map_or(true, |mut rd| rd.next().is_none()),
        "问不在盘上落东西"
    );
}

#[test]
fn done_also_sweeps_an_empty_slot_left_by_a_failed_enter() {
    let d = test_home::scratch("outcome-sweep-empty");
    let o = own(&d);
    // 建了格却没记上「在做」（写那一份时盘出了错）的那一种。
    let empty = slot_of(&o, "t-sweep-empty", "left");
    o.ensure_dir(&empty).expect("建格");
    fresh(&o, "t-sweep-empty", "k1", T0)
        .done(&1, T0)
        .expect("记下");
    assert!(
        crate::platform::fs::Ro::metadata(empty.as_path()).is_err(),
        "空格该清掉"
    );
    assert!(
        crate::platform::fs::Ro::metadata(slot_of(&o, "t-sweep-empty", "k1").as_path()).is_ok(),
        "刚记下的那一格留着"
    );
}

/// 同一编号换了入参：做了的 · 在做的 · 断在半路的都回 `id_reused`，不拿别人的结局回、也不当新的做；过了保留期 ⇒ 照新的一趟。
#[test]
fn the_same_key_with_another_request_is_id_reused_in_every_state() {
    let d = test_home::scratch("outcome-reused");
    let o = own(&d);
    let reused = |cmd: &str, now: i64| {
        let e = enter::<serde_json::Value>(&o, cmd, "k1", &"another request", now)
            .expect_err("换了入参该拒");
        assert_eq!(e.code.as_deref(), Some("id_reused"), "{cmd}");
    };
    fresh(&o, "t-reused-done", "k1", T0)
        .done(&1, T0)
        .expect("记下");
    reused("t-reused-done", T0 + 1);
    let held = fresh(&o, "t-reused-doing", "k1", T0);
    reused("t-reused-doing", T0 + 1);
    drop(held);
    reused("t-reused-doing", T0 + 2);
    let late = T0 + SEEN_KEEP_MS + 10;
    assert!(matches!(
        enter::<serde_json::Value>(&o, "t-reused-done", "k1", &"another request", late)
            .expect("过了保留期"),
        Entered::Fresh(_)
    ));
}

/// 断在半路交来的凭条照新的一趟跑完、记下结局 ⇒ 再交是重放。
#[test]
fn a_cut_run_that_says_done_replays_afterwards() {
    let d = test_home::scratch("outcome-cut-done");
    let o = own(&d);
    drop(fresh(&o, "t-cut-done", "k1", T0));
    let Entered::Cut(run) = enter::<i64>(&o, "t-cut-done", "k1", &REQ, T0 + 1).expect("再进")
    else {
        panic!("该是断在半路");
    };
    run.done(&7, T0 + 2).expect("记下");
    assert!(matches!(
        enter::<i64>(&o, "t-cut-done", "k1", &REQ, T0 + 3).expect("再进"),
        Entered::Replay(7)
    ));
}

/// 保留期只住契约那一份：簿的源码不另定保留期的数。
#[test]
fn the_keep_period_is_the_contract_one() {
    let src = include_str!("../../../../src/backend/wire/outcome/mod.rs");
    let prod = guard_core::production_code(src);
    assert!(
        !prod.contains("KEEP_MS: i64") && prod.contains("SEEN_KEEP_MS"),
        "结局簿另定了保留期的数：只引 `cmd_wire::sessions::record::queue::SEEN_KEEP_MS`"
    );
}
