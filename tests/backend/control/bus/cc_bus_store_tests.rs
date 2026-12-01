use super::*;
use crate::control::bus::rules::Admitted;
use crate::control::bus::wire::BusEnvelope;
use std::path::{Path, PathBuf};

const A: &str = "0f3c2a1e-1111-2222-3333-444455556666";
const B: &str = "9a8b7c6d-aaaa-bbbb-cccc-ddddeeeeffff";

fn own(d: &Path) -> crate::platform::fs::Own {
    crate::platform::fs::Own::issue_data_at(d)
}

fn bus(d: &Path) -> PathBuf {
    d.join(DIR)
}

fn env(to: &str, title: &str, id: &str) -> BusEnvelope {
    BusEnvelope {
        id: id.to_string(),
        ts: "2026-10-27T00:00:00Z".to_string(),
        from: A.to_string(),
        to: to.to_string(),
        tier: 2,
        act: cmd_wire::bus::BusAct::Inform,
        title: title.to_string(),
        re: None,
        refs: vec![],
        text: "占位正文".to_string(),
    }
}

/// 投下了、不敲 · 投下了、敲（`deliver` 的两种「收下」）。
const NEW: Result<Admitted, Said> = Ok(Admitted::Fresh { knock: false });
const KNOCK: Result<Admitted, Said> = Ok(Admitted::Fresh { knock: true });

/// 带键：同一个信件编号投两次 ⇒ 第二次是重放：收件箱仍一行、账不动；锁外那一读认得出收过的编号。
#[test]
fn the_same_letter_id_twice_is_a_replay_and_writes_nothing() {
    let d = test_home::scratch("replay");
    assert_eq!(deliver(&own(&d), &env(B, "t", "m1"), 1_000), NEW);
    let state = std::fs::read(bus(&d).join("state.json")).unwrap();
    assert!(known(&own(&d), "m1", 2_000));
    assert!(!known(&own(&d), "m2", 2_000));
    assert_eq!(
        deliver(&own(&d), &env(B, "t", "m1"), 2_000),
        Ok(Admitted::Replay)
    );
    assert_eq!(unread(&bus(&d), B).unwrap(), 1, "收件箱仍一行");
    assert_eq!(
        std::fs::read(bus(&d).join("state.json")).unwrap(),
        state,
        "账不动"
    );
}

fn token_of(d: &Path, sid: &str, max: Option<usize>) -> String {
    peek(&bus(d), sid, max).unwrap().expect("有新的").token()
}

#[test]
fn a_delivered_letter_is_peeked_then_committed_and_unread_drops_to_zero() {
    let d = test_home::scratch("cycle");
    assert_eq!(deliver(&own(&d), &env(B, "t1", "m1"), 1_000), NEW);
    assert_eq!(unread(&bus(&d), B).unwrap(), 1);
    let p = peek(&bus(&d), B, None).unwrap().expect("有一封");
    assert_eq!(p.lines.len(), 1);
    let e: BusEnvelope = serde_json::from_str(&p.lines[0]).unwrap();
    assert_eq!(e.title, "t1");
    // peek 不写：再看一次还是同一段。
    assert_eq!(peek(&bus(&d), B, None).unwrap().unwrap().token(), p.token());
    assert_eq!(unread(&bus(&d), B).unwrap(), 1, "peek 不推已读位置");
    assert_eq!(commit(&own(&d), B, &p.token()), Ok(1));
    assert_eq!(unread(&bus(&d), B).unwrap(), 0);
    assert!(peek(&bus(&d), B, None).unwrap().is_none(), "读完了没有新的");
}

#[test]
fn a_duplicate_is_refused_and_not_written() {
    let d = test_home::scratch("dup");
    deliver(&own(&d), &env(B, "same", "m1"), 1_000).unwrap();
    let c = deliver(&own(&d), &env(B, "same", "m2"), 1_500)
        .unwrap_err()
        .code;
    assert_eq!(c.as_deref(), Some("duplicate"));
    assert_eq!(unread(&bus(&d), B).unwrap(), 1, "收件箱只一行");
}

#[test]
fn the_same_token_commits_once_and_a_changed_inbox_is_caught() {
    let d = test_home::scratch("cas");
    deliver(&own(&d), &env(B, "t1", "m1"), 1_000).unwrap();
    let tok = token_of(&d, B, None);
    assert_eq!(commit(&own(&d), B, &tok), Ok(1));
    assert_eq!(
        commit(&own(&d), B, &tok).unwrap_err().code.as_deref(),
        Some("stale"),
        "第二个读者照常处理手上那段"
    );
    // 第 to 行在两跳之间换了 ⇒ changed。
    deliver(&own(&d), &env(B, "t2", "m2"), 2_000).unwrap();
    let tok = token_of(&d, B, None);
    std::fs::write(
        bus(&d).join(format!("{B}.jsonl")),
        format!(
            "{}\n{}\n",
            serde_json::to_string(&env(B, "t1", "m1")).unwrap(),
            serde_json::to_string(&env(B, "换了", "mx")).unwrap()
        ),
    )
    .unwrap();
    assert_eq!(
        commit(&own(&d), B, &tok).unwrap_err().code.as_deref(),
        Some("changed")
    );
    assert_eq!(unread(&bus(&d), B).unwrap(), 1, "没推");
    for bad in ["", "1.2", "a.b.c", "1.2.zz", "0.0.0000000000000000"] {
        assert_eq!(
            commit(&own(&d), B, bad).unwrap_err().code.as_deref(),
            Some("bad_token"),
            "{bad:?}"
        );
    }
}

#[test]
fn max_lines_reads_a_backlog_in_slices() {
    let d = test_home::scratch("slices");
    for i in 0..5 {
        deliver(
            &own(&d),
            &env(B, &format!("t{i}"), &format!("m{i}")),
            1_000 + i,
        )
        .unwrap();
    }
    let p = peek(&bus(&d), B, Some(2)).unwrap().unwrap();
    assert_eq!((p.from, p.to, p.lines.len()), (0, 2, 2));
    commit(&own(&d), B, &p.token()).unwrap();
    let p = peek(&bus(&d), B, Some(2)).unwrap().unwrap();
    assert_eq!((p.from, p.to), (2, 4));
    assert_eq!(unread(&bus(&d), B).unwrap(), 3);
}

#[test]
fn a_truncated_inbox_is_read_from_the_top_and_the_position_heals() {
    let d = test_home::scratch("trunc");
    for i in 0..3 {
        deliver(
            &own(&d),
            &env(B, &format!("t{i}"), &format!("m{i}")),
            1_000 + i,
        )
        .unwrap();
    }
    commit(&own(&d), B, &token_of(&d, B, None)).unwrap();
    std::fs::write(
        bus(&d).join(format!("{B}.jsonl")),
        format!(
            "{}\n",
            serde_json::to_string(&env(B, "only", "my")).unwrap()
        ),
    )
    .unwrap();
    assert_eq!(unread(&bus(&d), B).unwrap(), 1, "位置比行数大 ⇒ 按 0 算");
    let p = peek(&bus(&d), B, None).unwrap().unwrap();
    assert_eq!((p.from, p.to), (3, 1));
    assert_eq!(commit(&own(&d), B, &p.token()), Ok(1));
}

#[test]
fn the_roster_lists_session_shaped_inboxes_with_their_unread() {
    let d = test_home::scratch("roster");
    deliver(&own(&d), &env(B, "t", "m1"), 1_000).unwrap();
    deliver(&own(&d), &env(A, "t", "m2"), 1_000).unwrap();
    commit(&own(&d), A, &token_of(&d, A, None)).unwrap();
    std::fs::write(bus(&d).join("--help.jsonl"), "x\n").unwrap();
    std::fs::write(bus(&d).join("legacy_name.jsonl"), "x\n").unwrap();
    let mut got = inboxes(&bus(&d)).unwrap();
    got.sort();
    let mut want = vec![(A.to_string(), 0), (B.to_string(), 1)];
    want.sort();
    assert_eq!(got, want);
    assert!(
        inboxes(&d.join("nothing-here")).unwrap().is_empty(),
        "没投过信 ⇒ 空名单"
    );
}

#[test]
fn reading_never_writes() {
    let d = test_home::scratch("ro");
    deliver(&own(&d), &env(B, "t", "m1"), 1_000).unwrap();
    // 这个目录里写得出的只有那两份（收件箱 · 状态文件）：逐份比字节与修改时刻。
    let snap = || {
        [format!("{B}.jsonl"), "state.json".to_string()]
            .iter()
            .map(|n| {
                let p = bus(&d).join(n);
                (
                    std::fs::read(&p).unwrap(),
                    std::fs::metadata(&p).unwrap().modified().unwrap(),
                )
            })
            .collect::<Vec<_>>()
    };
    let before = snap();
    let _ = peek(&bus(&d), B, None).unwrap();
    let _ = unread(&bus(&d), B).unwrap();
    let _ = inboxes(&bus(&d)).unwrap();
    let _ = tail(&bus(&d), B, 10).unwrap();
    assert_eq!(snap(), before);
    assert_eq!(tail(&bus(&d), B, 10).unwrap().len(), 1);
}

/// 一档那一封：收件人那条会话的输入队（同一台）此刻的名单。
fn queue_of(home: &Path, sid: &str) -> Vec<cmd_wire::sessions::record::queue::QueueItem> {
    let own = crate::platform::fs::Own::issue_at(home);
    crate::history::session_queue::read(&own, sid, 2_000)
        .unwrap()
        .items
}

fn tier1(to: &str, title: &str, id: &str) -> BusEnvelope {
    BusEnvelope {
        tier: 1,
        ..env(to, title, id)
    }
}

#[test]
fn a_tier_one_letter_knocks_by_queueing_one_line_for_the_recipient() {
    let h = test_home::scratch("knock");
    let own = crate::platform::fs::Own::issue_at(&h);
    assert_eq!(deliver(&own, &tier1(B, "合一下", "m1"), 1_000), KNOCK);
    let q = queue_of(&h, B);
    assert_eq!(q.len(), 1, "收件人的输入队多一条");
    assert_eq!(q[0].end, "cc-bus", "发自 cc-bus");
    assert_eq!(
        q[0].id, "cc-bus-m1",
        "id 由那一封的 id 来（重投只入队一次）"
    );
    assert!(q[0].text.contains(A), "那一句说是谁来的信");
    assert!(q[0].text.contains("cc-bus recv"), "叫对方去收信");
    assert!(
        !q[0].text.contains("合一下") && !q[0].text.contains("占位正文"),
        "不带标题与正文：那一句是对方的输入"
    );
    // 去抖窗里第二封照收、不再敲。
    assert_eq!(deliver(&own, &tier1(B, "又一封", "m2"), 1_500), NEW);
    assert_eq!(queue_of(&h, B).len(), 1);
    assert_eq!(unread(&h.join(".cc-monitor").join(DIR), B).unwrap(), 2);
}

#[test]
fn a_tier_two_letter_never_touches_the_input_queue() {
    let h = test_home::scratch("noknock");
    let own = crate::platform::fs::Own::issue_at(&h);
    assert_eq!(deliver(&own, &env(B, "t", "m1"), 1_000), NEW);
    assert!(queue_of(&h, B).is_empty());
}

#[test]
fn a_knock_that_cannot_be_queued_still_keeps_the_letter() {
    // 只有数据目录、没有家目录 ⇒ 输入队那一处写不了：信照收，投信不算失败。
    let d = test_home::scratch("knockfail");
    assert_eq!(deliver(&own(&d), &tier1(B, "t", "m1"), 1_000), KNOCK);
    assert_eq!(unread(&bus(&d), B).unwrap(), 1);
}

#[test]
fn the_state_file_version_is_kept_by_the_declaration() {
    let d = test_home::scratch("version");
    std::fs::create_dir_all(bus(&d)).unwrap();
    let state = bus(&d).join("state.json");
    // 没写 `version` 的一份当第 1 版读。
    std::fs::write(&state, br#"{"pos":{}}"#).unwrap();
    assert_eq!(deliver(&own(&d), &env(B, "t", "m1"), 1_000), NEW);
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&state).unwrap()).unwrap();
    assert_eq!(v["version"], 1, "写回的那一份带声明表那一版");
    // 比声明新 ⇒ 不投、盘上字节不动。
    let newer = br#"{"version":2,"pos":{}}"#;
    std::fs::write(&state, newer).unwrap();
    let inbox = std::fs::read(bus(&d).join(format!("{B}.jsonl"))).unwrap();
    assert!(deliver(&own(&d), &env(B, "t", "m2"), 2_000).is_err());
    assert_eq!(std::fs::read(&state).unwrap(), newer);
    assert_eq!(
        std::fs::read(bus(&d).join(format!("{B}.jsonl"))).unwrap(),
        inbox
    );
}

// ── 先记账再落信 · 读过的裁掉 · 一份坏只坏那一份 ──────────────────────────────

// 这一趟里第几次写（0 起）照排好的不成（`(排好的, 已写几次)`）。
thread_local! {
    static BREAK: std::cell::RefCell<(Vec<usize>, usize)> =
        const { std::cell::RefCell::new((Vec::new(), 0)) };
}

/// 生产段 `broken` 在测试档问的那一口：这一次写照排好的不成 ⇒ 真（每问一次记一次写）。
pub(super) fn broken_now() -> bool {
    BREAK.with(|b| {
        let mut b = b.borrow_mut();
        let n = b.1;
        b.1 += 1;
        b.0.contains(&n)
    })
}

/// 这一趟里第几次写（0 起）照排好的不成。
fn breaking<T>(at: &[usize], f: impl FnOnce() -> T) -> T {
    BREAK.with(|b| *b.borrow_mut() = (at.to_vec(), 0));
    let out = f();
    BREAK.with(|b| *b.borrow_mut() = (Vec::new(), 0));
    out
}

/// 账写不进 ⇒ 收件箱一行不加（先记账、再落信）。
#[test]
fn a_ledger_that_cannot_be_written_leaves_the_inbox_alone() {
    let d = test_home::scratch("ledger-first");
    deliver(&own(&d), &env(B, "t0", "m0"), 1_000).unwrap();
    let got = breaking(&[0], || deliver(&own(&d), &env(B, "t1", "m1"), 2_000));
    assert!(got.is_err(), "{got:?}");
    assert_eq!(unread(&bus(&d), B).unwrap(), 1, "账没写成，信却落了");
    assert!(!known(&own(&d), "m1", 3_000));
}

/// 账写成、收件箱写不成 ⇒ 账回到投之前那一份，同号再投照新的收。
#[test]
fn an_inbox_that_cannot_be_written_rolls_the_ledger_back() {
    let d = test_home::scratch("inbox-fails");
    deliver(&own(&d), &env(B, "t0", "m0"), 1_000).unwrap();
    let before = std::fs::read(bus(&d).join("state.json")).unwrap();
    let got = breaking(&[1], || deliver(&own(&d), &env(B, "t1", "m1"), 2_000));
    assert!(got.is_err(), "{got:?}");
    assert_eq!(
        std::fs::read(bus(&d).join("state.json")).unwrap(),
        before,
        "账没写回去"
    );
    assert_eq!(deliver(&own(&d), &env(B, "t1", "m1"), 3_000), NEW);
    assert_eq!(unread(&bus(&d), B).unwrap(), 2);
}

/// 收件箱写不成、账也写不回去 ⇒ 这一趟回 `unsure`（说不出真话，不说成失败），收件箱没有这一封、不多投。
#[test]
fn when_the_rollback_fails_too_the_send_is_unsure_and_never_doubled() {
    let d = test_home::scratch("rollback-fails");
    deliver(&own(&d), &env(B, "t0", "m0"), 1_000).unwrap();
    let got = breaking(&[1, 2], || deliver(&own(&d), &env(B, "t1", "m1"), 2_000));
    assert_eq!(got.unwrap_err().code.as_deref(), Some("unsure"));
    assert_eq!(
        deliver(&own(&d), &env(B, "t1", "m1"), 3_000),
        Ok(Admitted::Replay)
    );
    assert_eq!(unread(&bus(&d), B).unwrap(), 1);
}

fn fill(d: &Path, n: usize) {
    let body: String = (0..n)
        .map(|i| serde_json::to_string(&env(B, &format!("t{i}"), &format!("m{i}"))).unwrap() + "\n")
        .collect();
    std::fs::write(bus(d).join(format!("{B}.jsonl")), body).unwrap();
}

/// 读过的至多留 `READ_KEEP` 行：更早的裁掉、位置跟着减，未读数不变，`tail` 读得到最后读过的那几行。
#[test]
fn committing_trims_what_was_read_beyond_the_keep() {
    let d = test_home::scratch("trim");
    deliver(&own(&d), &env(B, "seed", "seed"), 1_000).unwrap();
    let n = READ_KEEP + 5;
    fill(&d, n);
    let read = READ_KEEP + 3;
    let tok = token_of(&d, B, Some(read));
    let to = commit(&own(&d), B, &tok).unwrap();
    assert_eq!(to, read as u64, "位置是绝对行号，裁不改它");
    assert_eq!(unread(&bus(&d), B).unwrap(), 2, "未读数变了");
    assert_eq!(inboxes(&bus(&d)).unwrap(), vec![(B.to_string(), 2)]);
    assert_eq!(
        commit(&own(&d), B, &tok).unwrap_err().code.as_deref(),
        Some("stale"),
        "裁过之后同一张令牌再交该是 stale"
    );
    let rows = tail(&bus(&d), B, n).unwrap();
    assert_eq!(rows.len(), READ_KEEP + 2, "读过的没裁到 READ_KEEP 行");
    let first: BusEnvelope = serde_json::from_str(&rows[0]).unwrap();
    assert_eq!(first.title, format!("t{}", read - READ_KEEP));
    let p = peek(&bus(&d), B, None).unwrap().unwrap();
    let e: BusEnvelope = serde_json::from_str(&p.lines[0]).unwrap();
    assert_eq!(e.title, format!("t{read}"), "裁过之后接着读的不是下一封");
    // 裁过之后再读再交：令牌照绝对行号、读到末尾。
    let tok = token_of(&d, B, None);
    assert_eq!(commit(&own(&d), B, &tok), Ok(n as u64));
    assert_eq!(unread(&bus(&d), B).unwrap(), 0);
    assert_eq!(tail(&bus(&d), B, n).unwrap().len(), READ_KEEP);
    // 恰好读到 READ_KEEP 行不裁；多一行裁一行。
    for (read, keep) in [(READ_KEEP, READ_KEEP + 2), (READ_KEEP + 1, READ_KEEP + 1)] {
        let d = test_home::scratch("trim-edge");
        deliver(&own(&d), &env(B, "seed", "seed"), 1_000).unwrap();
        fill(&d, READ_KEEP + 2);
        commit(&own(&d), B, &token_of(&d, B, Some(read))).unwrap();
        assert_eq!(
            tail(&bus(&d), B, READ_KEEP + 2).unwrap().len(),
            keep,
            "读了 {read} 行"
        );
    }
}

/// commit 换收件箱不成 ⇒ 什么都不变；写位置不成 ⇒ 收件箱换回原样、位置不动。
#[test]
fn a_commit_that_cannot_write_leaves_inbox_and_position_as_they_were() {
    for at in [&[0][..], &[1][..]] {
        let d = test_home::scratch("trim-fail");
        deliver(&own(&d), &env(B, "seed", "seed"), 1_000).unwrap();
        fill(&d, READ_KEEP + 5);
        let inbox = bus(&d).join(format!("{B}.jsonl"));
        let (body, st) = (
            std::fs::read(&inbox).unwrap(),
            std::fs::read(bus(&d).join("state.json")).unwrap(),
        );
        let tok = token_of(&d, B, Some(READ_KEEP + 3));
        assert!(
            breaking(at, || commit(&own(&d), B, &tok)).is_err(),
            "{at:?}"
        );
        assert_eq!(std::fs::read(&inbox).unwrap(), body, "{at:?} 收件箱变了");
        assert_eq!(
            std::fs::read(bus(&d).join("state.json")).unwrap(),
            st,
            "{at:?} 位置变了"
        );
        assert_eq!(commit(&own(&d), B, &tok), Ok(READ_KEEP as u64 + 3));
    }
}

/// 一份收件箱读不出 ⇒ 名单照列别的，不列它（不拿 0 冒充）。
#[test]
fn one_unreadable_inbox_does_not_sink_the_roster() {
    let d = test_home::scratch("roster-bad");
    deliver(&own(&d), &env(B, "t", "m1"), 1_000).unwrap();
    std::fs::create_dir(bus(&d).join(format!("{A}.jsonl"))).unwrap();
    assert_eq!(inboxes(&bus(&d)).unwrap(), vec![(B.to_string(), 1)]);
}

// ── 收件箱追加 ──────────────────────────────────────────────────────────────

#[cfg(unix)]
fn node_of(p: &Path) -> u64 {
    std::os::unix::fs::MetadataExt::ino(&std::fs::metadata(p).unwrap())
}
#[cfg(not(unix))]
fn node_of(_: &Path) -> u64 {
    0
}

/// 投 N 封：收件箱每封只长那一行（文件长逐封只多那一行的字节，文件节点不换）；末尾半行不算一封，
/// 下一封投进来之后半行没了、整行都在。
#[test]
fn each_letter_appends_only_its_line_and_a_half_line_is_dropped() {
    let d = test_home::scratch("append");
    deliver(&own(&d), &env(B, "t0", "m0"), 1_000).unwrap();
    let inbox = bus(&d).join(format!("{B}.jsonl"));
    let node = node_of(&inbox);
    for i in 1..5 {
        let before = std::fs::metadata(&inbox).unwrap().len();
        let e = env(B, &format!("t{i}"), &format!("m{i}"));
        assert_eq!(deliver(&own(&d), &e, 1_000 + i as i64), NEW);
        let grew = std::fs::metadata(&inbox).unwrap().len() - before;
        assert_eq!(
            grew,
            serde_json::to_string(&e).unwrap().len() as u64 + 1,
            "第 {i} 封写的不止那一行"
        );
        assert_eq!(node_of(&inbox), node, "第 {i} 封整份换了收件箱");
    }
    {
        use std::io::Write as _;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&inbox)
            .unwrap();
        f.write_all(b"{\"id\":\"half").unwrap();
    }
    assert_eq!(unread(&bus(&d), B).unwrap(), 5, "半行被算成一封");
    assert_eq!(tail(&bus(&d), B, 10).unwrap().len(), 5);
    assert_eq!(deliver(&own(&d), &env(B, "t5", "m5"), 2_000), NEW);
    let body = std::fs::read_to_string(&inbox).unwrap();
    assert!(
        !guard_core::contains_word(&body, "half"),
        "半行留着：{body}"
    );
    assert!(body.ends_with('\n'));
    let rows: Vec<BusEnvelope> = body
        .lines()
        .map(|l| serde_json::from_str(l).expect("整行都是一封"))
        .collect();
    assert_eq!(rows.len(), 6);
    assert_eq!(rows[5].title, "t5");
}
