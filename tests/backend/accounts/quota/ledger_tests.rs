//! 额度账：回包读数 → 按号记账 → 落盘 → 读帧，逐字段对得上；只在显示变了时推。

use super::*;
use crate::agents::{QuotaReading, QuotaStatus, QuotaWindow};
use std::path::PathBuf;

fn reading(used_5h: f64, refused: bool) -> QuotaReading {
    QuotaReading {
        status: Some(if refused {
            QuotaStatus::Rejected
        } else {
            QuotaStatus::Allowed
        }),
        refused,
        limiting: Some("five_hour".into()),
        resets_at: Some(1_800_003_600),
        windows: vec![QuotaWindow {
            name: "five_hour".into(),
            used: Some(used_5h),
            resets_at: Some(1_800_003_600),
            warned_at: None,
        }],
        overage: None,
    }
}

/// 这一条额度账自己的节点通道（不经进程里那一条：别的判据也往那一条发）。
struct Rung(tokio::sync::broadcast::Receiver<crate::accounts::rotation::nodes::Node>);

impl Rung {
    /// 自上次看以来来过「显示变了」的节点（看过就清）。
    fn has_changed(&mut self) -> Result<bool, ()> {
        let mut any = false;
        while let Ok(n) = self.0.try_recv() {
            assert_eq!(
                n.source,
                crate::accounts::rotation::nodes::Source::Reading,
                "{n:?}"
            );
            any = true;
        }
        Ok(any)
    }

    fn mark_unchanged(&mut self) {
        let _ = self.has_changed();
    }
}

fn ringing(path: Option<PathBuf>) -> (Ledger, Rung) {
    let tx = tokio::sync::broadcast::channel(16).0;
    let rx = tx.subscribe();
    let mut l = Ledger::at(path);
    l.nodes = tx;
    (l, Rung(rx))
}

fn on_disk(path: &std::path::Path) -> Book {
    match read_at(path) {
        Read::Present(b) => b,
        other => panic!("盘上应当读得懂，实得 {other:?}"),
    }
}

#[test]
fn a_reading_lands_under_its_account_on_disk_and_on_the_wire_field_for_field() {
    let d = test_home::scratch("land");
    let path = d.join(FILE_NAME);
    // 写句柄的数据目录那一根就是这个临时目录（落点同 `path`）。
    let own = crate::platform::fs::Own::issue_data_at(&d);
    let (l, mut rx) = ringing(Some(path.clone()));
    record_seen(
        &l,
        &own,
        None,
        "claude-code",
        "q",
        reading(0.42, false),
        1_800_000_000,
    );
    let want = Observed {
        agent: "claude-code".into(),
        account: "q".into(),
        seen_at: 1_800_000_000,
        reading: reading(0.42, false),
        windows_seen: Default::default(),
        trend: [(
            "five_hour".to_string(),
            Trend {
                since: 1_800_000_000,
                steps: Vec::new(),
            },
        )]
        .into(),
        per_pct: Default::default(),
        history: Default::default(),
        reread_failed: Default::default(),
        reread_miss: None,
    };
    assert_eq!(on_disk(&path).accounts, vec![want.clone()]);
    assert_eq!(l.entry("claude-code", "q"), Some(want.clone()));
    assert!(
        rx.has_changed().expect("通道在"),
        "第一次看到这个号 ⇒ 推一下"
    );
    let w = answered(Some(&path), 1_800_000_100);
    assert_eq!(w["state"], "present");
    assert_eq!(w["now"], 1_800_000_100u64);
    assert_eq!(
        w["accounts"],
        serde_json::json!([{
            "agent": "claude-code",
            "account": "q",
            "seenAt": 1_800_000_000u64,
            "reading": {
                "status": "allowed",
                "refused": false,
                "limiting": "five_hour",
                "resetsAt": 1_800_003_600u64,
                "windows": [{"name": "five_hour", "used": 0.42, "resetsAt": 1_800_003_600u64}],
            },
        }])
    );
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn only_a_change_you_could_see_pushes_and_quiet_repeats_reach_disk_at_most_every_six_hours() {
    let d = test_home::scratch("quiet");
    let path = d.join(FILE_NAME);
    // 写句柄的数据目录那一根就是这个临时目录（落点同 `path`）。
    let own = crate::platform::fs::Own::issue_data_at(&d);
    let (l, mut rx) = ringing(Some(path.clone()));
    record_seen(
        &l,
        &own,
        None,
        "claude-code",
        "q",
        reading(0.420, false),
        1_000,
    );
    rx.mark_unchanged();
    // 取整后的百分比没变（42%）⇒ 不推、盘上的时刻不动。
    record_seen(
        &l,
        &own,
        None,
        "claude-code",
        "q",
        reading(0.4204, false),
        1_010,
    );
    assert!(!rx.has_changed().expect("通道在"));
    assert_eq!(on_disk(&path).accounts[0].seen_at, 1_000);
    assert_eq!(l.entry("claude-code", "q").map(|e| e.seen_at), Some(1_010));
    // 够久了 ⇒ 落一次盘，仍不推。
    record_seen(
        &l,
        &own,
        None,
        "claude-code",
        "q",
        reading(0.4204, false),
        1_000 + SEEN_FLUSH,
    );
    assert!(!rx.has_changed().expect("通道在"));
    assert_eq!(on_disk(&path).accounts[0].seen_at, 1_000 + SEEN_FLUSH);
    // 43% ⇒ 推、立刻落。
    record_seen(
        &l,
        &own,
        None,
        "claude-code",
        "q",
        reading(0.43, false),
        1_000 + SEEN_FLUSH + 1,
    );
    assert!(rx.has_changed().expect("通道在"));
    assert_eq!(on_disk(&path).accounts[0].seen_at, 1_000 + SEEN_FLUSH + 1);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn two_accounts_keep_two_rows_and_a_restart_remembers_both() {
    let d = test_home::scratch("two");
    let path = d.join(FILE_NAME);
    // 写句柄的数据目录那一根就是这个临时目录（落点同 `path`）。
    let own = crate::platform::fs::Own::issue_data_at(&d);
    let (l, _rx) = ringing(Some(path.clone()));
    record_seen(&l, &own, None, "claude-code", "q", reading(0.1, false), 10);
    record_seen(&l, &own, None, "claude-code", "a", reading(1.0, true), 11);
    let book = on_disk(&path);
    let names: Vec<&str> = book.accounts.iter().map(|e| e.account.as_str()).collect();
    assert_eq!(names, ["a", "q"]);
    let again = Ledger::at(Some(path.clone()));
    assert_eq!(
        again.entry("claude-code", "a").map(|e| e.reading.refused),
        Some(true)
    );
    assert_eq!(again.entry("claude-code", "q").map(|e| e.seen_at), Some(10));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_file_it_cannot_read_is_left_alone_and_said_so() {
    let d = test_home::scratch("bad");
    let path = d.join(FILE_NAME);
    // 写句柄的数据目录那一根就是这个临时目录（落点同 `path`）。
    let own = crate::platform::fs::Own::issue_data_at(&d);
    std::fs::write(&path, "not json").expect("write");
    let (l, _rx) = ringing(Some(path.clone()));
    record_seen(&l, &own, None, "claude-code", "q", reading(0.1, false), 10);
    assert_eq!(std::fs::read_to_string(&path).expect("read"), "not json");
    assert_eq!(answered(Some(&path), 0)["state"], "unreadable");
    assert_eq!(answered(Some(&d.join("absent.json")), 0)["state"], "absent");
    assert_eq!(answered(None, 0)["state"], "unreadable");
    let _ = std::fs::remove_dir_all(&d);
}

/// 版本照声明表：落一笔之后盘上顶层是 `version: 1`；盘上那份比这一版新 ⇒ 读不出来、这一笔不落、一个字节不动。
#[test]
fn the_book_carries_its_version_and_a_newer_one_is_left_alone() {
    let d = test_home::scratch("version");
    let path = d.join(FILE_NAME);
    let own = crate::platform::fs::Own::issue_data_at(&d);
    let (l, _rx) = ringing(Some(path.clone()));
    record_seen(&l, &own, None, "claude-code", "q", reading(0.1, false), 10);
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    assert_eq!(v["version"], serde_json::json!(1), "没带声明的版本：{v}");
    let newer = r#"{"version":2,"accounts":[]}"#;
    std::fs::write(&path, newer).unwrap();
    assert_eq!(answered(Some(&path), 0)["state"], "unreadable");
    let (l, _rx) = ringing(Some(path.clone()));
    record_seen(&l, &own, None, "claude-code", "q", reading(0.2, false), 20);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        newer,
        "新版那份被动了"
    );
    let _ = std::fs::remove_dir_all(&d);
}

// ── 第二个来源（`quota-probe`）：按窗口合并 · 两个写者谁也冲不掉谁 ─────────────────────

fn win(name: &str, used: f64, resets_at: Option<u64>) -> QuotaWindow {
    QuotaWindow {
        name: name.into(),
        used: Some(used),
        resets_at,
        warned_at: None,
    }
}

fn names(o: &Observed) -> Vec<&str> {
    o.reading.windows.iter().map(|w| w.name.as_str()).collect()
}

/// ★ 报用量记进同一条账：只并窗口（按模型那一档多出来、同名的盖掉），回包头那几格（状态 · 卡在哪）不动，被拒那一记看到得更晚的带窗用量清掉；
/// 每个窗口记自己几点、从哪看到的；下一份回包头只盖它带着的窗口，报用量那一档留着。
#[test]
fn a_probe_merges_windows_into_the_same_entry_and_headers_do_not_wash_them_out() {
    let d = test_home::scratch("probe-merge");
    let path = d.join(FILE_NAME);
    // 写句柄的数据目录那一根就是这个临时目录（落点同 `path`）。
    let own = crate::platform::fs::Own::issue_data_at(&d);
    let (l, mut rx) = ringing(Some(path.clone()));
    record_seen(&l, &own, None, "claude-code", "q", reading(0.42, true), 100);
    rx.mark_unchanged();
    let got = record_probe(
        &l,
        &own,
        "claude-code",
        "q",
        vec![
            win("five_hour", 0.45, Some(1_800_003_600)),
            win("seven_day_fable", 0.0, None),
        ],
        200,
    )
    .expect("落盘");
    assert_eq!(names(&got), ["five_hour", "seven_day_fable"]);
    // 报用量比那一份被拒的回包头看到得晚、带窗 ⇒ 上游这一回答过了，被拒那一记不再作数；状态 · 卡在哪照旧只随回包头变。
    assert!(!got.reading.refused, "更晚的带窗用量清掉被拒");
    assert_eq!(
        got.reading.status,
        Some(QuotaStatus::Rejected),
        "状态那一格只随回包头变"
    );
    assert_eq!(got.reading.limiting.as_deref(), Some("five_hour"));
    assert_eq!(got.reading.windows[0].used, Some(0.45));
    assert_eq!(
        got.window_seen("seven_day_fable"),
        WindowSeen {
            at: 200,
            from: Source::Usage
        }
    );
    assert_eq!(got.seen_at, 200);
    assert!(rx.has_changed().expect("通道在"), "显示变了 ⇒ 推");
    assert_eq!(on_disk(&path).accounts, vec![got.clone()]);
    // 下一份回包头只带 five_hour：盖掉它、留着 seven_day_fable（与它几点、从哪看到的）。
    record_seen(&l, &own, None, "claude-code", "q", reading(0.5, false), 300);
    let after = on_disk(&path).accounts.remove(0);
    assert_eq!(names(&after), ["five_hour", "seven_day_fable"]);
    assert!(!after.reading.refused);
    assert_eq!(after.window_seen("five_hour").from, Source::Headers);
    assert_eq!(
        after.window_seen("seven_day_fable"),
        WindowSeen {
            at: 200,
            from: Source::Usage
        }
    );
    // 线上：只有来源 / 时刻与这一条不同的窗口才列出来。
    let wire = answered(Some(&path), 300);
    assert_eq!(
        wire["accounts"][0]["windowsSeen"],
        serde_json::json!({"seven_day_fable": {"at": 200, "from": "usage"}})
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// ★ 两个写者交错（常驻里的中转那一份内存账 · 一次性 CLI 的报用量）：谁也冲不掉谁的窗口；
/// 常驻那份在用的那一刻比盘上的戳，别人写过就并进来（不定时）。
#[test]
fn two_writers_interleaving_never_lose_a_window() {
    let d = test_home::scratch("two-writers");
    let path = d.join(FILE_NAME);
    // 写句柄的数据目录那一根就是这个临时目录（落点同 `path`）。
    let own = crate::platform::fs::Own::issue_data_at(&d);
    let resident = Ledger::at(Some(path.clone()));
    record_seen(
        &resident,
        &own,
        None,
        "claude-code",
        "q",
        reading(0.10, false),
        100,
    );
    // 另一个进程（CLI 一次性的那一形）：自己开一份账、只写报用量。
    let cli = Ledger::at(Some(path.clone()));
    record_probe(
        &cli,
        &own,
        "claude-code",
        "q",
        vec![win("seven_day_opus", 0.30, Some(1_800_500_000))],
        110,
    )
    .expect("落盘");
    // 常驻那份：下一次用的时候就看得见（比戳 ⇒ 并进来）。
    let seen = resident.entry("claude-code", "q").expect("有");
    assert_eq!(names(&seen), ["five_hour", "seven_day_opus"]);
    // 中转再记一份（显示变了 ⇒ 落盘）：报用量那一档留在盘上。
    record_seen(
        &resident,
        &own,
        None,
        "claude-code",
        "q",
        reading(0.20, false),
        120,
    );
    // CLI 那份还拿着旧的内存账：它再报一次，也冲不掉中转刚写的 five_hour。
    record_probe(
        &cli,
        &own,
        "claude-code",
        "q",
        vec![win("seven_day_opus", 0.31, Some(1_800_500_000))],
        130,
    )
    .expect("落盘");
    let disk = on_disk(&path).accounts.remove(0);
    assert_eq!(names(&disk), ["five_hour", "seven_day_opus"]);
    assert_eq!(disk.reading.windows[0].used, Some(0.20), "中转那一份留着");
    assert_eq!(disk.reading.windows[1].used, Some(0.31), "报用量那一份留着");
    // 中转的内存账：没变的观测不落盘，但下一次用的时候并进了 CLI 后来写的那份。
    record_seen(
        &resident,
        &own,
        None,
        "claude-code",
        "q",
        reading(0.2001, false),
        140,
    );
    let mem = resident.entry("claude-code", "q").expect("有");
    assert_eq!(mem.reading.windows[1].used, Some(0.31));
    assert_eq!(mem.reading.windows[0].used, Some(0.2001));
    let _ = std::fs::remove_dir_all(&d);
}

/// 只经报用量见过的号：回包头那几格是空的（没被拒 · 没说状态），窗口照报的。家推不出 ⇒ 报用量那一路照实失败（不只记在内存）。
#[test]
fn a_probe_on_a_fresh_account_and_without_a_home() {
    let d = test_home::scratch("probe-fresh");
    let path = d.join(FILE_NAME);
    // 写句柄的数据目录那一根就是这个临时目录（落点同 `path`）。
    let own = crate::platform::fs::Own::issue_data_at(&d);
    let l = Ledger::at(Some(path.clone()));
    let got = record_probe(
        &l,
        &own,
        "claude-code",
        "b",
        vec![win("five_hour", 0.0, None)],
        50,
    )
    .expect("落盘");
    assert!(!got.reading.refused);
    assert_eq!(got.reading.status, None);
    assert_eq!(names(&got), ["five_hour"]);
    assert!(record_probe(
        &Ledger::at(None),
        &crate::platform::fs::Own::for_tests(),
        "claude-code",
        "b",
        vec![],
        50
    )
    .is_err());
    let _ = std::fs::remove_dir_all(&d);
}

/// 读不懂的那份是成功应答里的一格：`reason` 只是那一句（路径 ＋ 原因词，不带解析器原话），原话进 `detail`（复制详情，命令 `quota-read` · 码 `unreadable`）。
#[test]
fn an_unreadable_book_answers_a_sentence_and_a_detail() {
    let dir = test_home::scratch("ledger-unreadable");
    let p = dir.join("quota.json");
    std::fs::write(&p, b"{not json").unwrap();
    let v = answered(Some(&p), 1);
    assert_eq!(v["state"], "unreadable");
    let reason = v["reason"].as_str().expect("reason");
    assert_eq!(
        reason,
        copy_text(
            "beOwnState.read.notJson",
            &[("path", &p.display().to_string())]
        )
    );
    let detail = v["detail"].as_str().expect("没有 detail");
    assert!(
        detail.contains("quota-read") && detail.contains("unreadable"),
        "{detail}"
    );
    assert!(
        detail.contains("key must be a string"),
        "解析器原话没进详情：{detail}"
    );
    let fine = answered(Some(&dir.join("absent.json")), 1);
    assert!(fine["detail"].is_null(), "不在那一形多出了详情：{fine}");
    std::fs::remove_dir_all(&dir).ok();
}

/// 5h 一个窗口的读数（重置时刻另给）。
fn reading_until(used_5h: f64, resets_at: u64) -> QuotaReading {
    QuotaReading {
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
    }
}

/// ★ 每个窗口记此前变过的值：值没变只是又看到一次 ⇒ 不动；值变了 ⇒ 旧值与它头一次看到的时刻记进变过的那几个；
/// 窗口重置了（重置时刻换了）⇒ 清掉。落盘的那份同样带着；quota-read 不往外给这一格。
#[test]
fn a_window_keeps_its_last_different_sample_until_it_resets() {
    let d = test_home::scratch("trend");
    let path = d.join(FILE_NAME);
    // 写句柄的数据目录那一根就是这个临时目录（落点同 `path`）。
    let own = crate::platform::fs::Own::issue_data_at(&d);
    let l = Ledger::at(Some(path.clone()));
    let t = 1_800_000_000;
    let reset = t + 18_000;
    let trend = |l: &Ledger| l.entry("claude-code", "q").expect("entry").trend["five_hour"].clone();
    record_seen(
        &l,
        &own,
        None,
        "claude-code",
        "q",
        reading_until(0.40, reset),
        t,
    );
    assert_eq!(
        trend(&l),
        Trend {
            since: t,
            steps: Vec::new()
        }
    );
    record_seen(
        &l,
        &own,
        None,
        "claude-code",
        "q",
        reading_until(0.40, reset),
        t + 60,
    );
    assert_eq!(
        trend(&l),
        Trend {
            since: t,
            steps: Vec::new()
        },
        "又看到一次同一个值不算新采样"
    );
    record_seen(
        &l,
        &own,
        None,
        "claude-code",
        "q",
        reading_until(0.46, reset),
        t + 600,
    );
    let want = Trend {
        since: t + 600,
        steps: vec![Sample {
            used: 0.40,
            since: t,
        }],
    };
    assert_eq!(trend(&l), want);
    assert_eq!(
        on_disk(&path).accounts[0].trend["five_hour"],
        want,
        "盘上那份没带上"
    );
    record_seen(
        &l,
        &own,
        None,
        "claude-code",
        "q",
        reading_until(0.02, reset + 18_000),
        t + 700,
    );
    assert_eq!(
        trend(&l),
        Trend {
            since: t + 700,
            steps: Vec::new()
        },
        "窗口重置了还留着上一窗的采样"
    );
    std::fs::remove_dir_all(&d).ok();
}

/// ★ 每号「1% ≈ 多少用量」：中转那一路的读数 ＋ 流里数到的用量 ⇒ 量出来那一刻记进账、落盘、显示态带上；
/// 量到之前账上没有这一格（不猜）；量出来超过 7 天就不作数。
#[test]
fn the_size_of_one_percent_is_measured_kept_and_aged() {
    let d = test_home::scratch("perpct");
    let path = d.join(FILE_NAME);
    let own = crate::platform::fs::Own::issue_data_at(&d);
    let l = Ledger::open(
        Some(path.clone()),
        tokio::sync::broadcast::channel(16).0,
        Default::default(),
    );
    let t = 1_800_000_000;
    let reset = t + 18_000;
    let sid = Some("s-perpct");
    let seen = |used: f64, at: u64| {
        record_seen(
            &l,
            &own,
            sid,
            "claude-code",
            "q",
            reading_until(used, reset),
            at,
        );
    };
    let used = |input: u64| {
        l.spend.heard(
            "s-perpct",
            &format!(
                r#"{{"type":"message_start","message":{{"usage":{{"input_tokens":{input}}}}}}}"#
            ),
            t,
        );
    };
    seen(0.10, t);
    used(1_000);
    seen(0.11, t + 60);
    for i in 0..5 {
        seen(0.11, t + 120 + i);
        used(10_000);
    }
    assert!(
        on_disk(&path).accounts[0].per_pct.is_empty(),
        "量到之前账上有了这一格"
    );
    seen(0.15, t + 600);
    let o = &on_disk(&path).accounts[0];
    assert_eq!(o.tokens_per_pct("five_hour", t + 600), Some(12_500));
    let key = |_: &str| None;
    assert_eq!(
        crate::accounts::quota::show::windows_of(o, &key, t + 600)[0].tokens_per_pct,
        Some(12_500),
        "显示态没带上"
    );
    assert_eq!(
        o.tokens_per_pct("five_hour", t + 600 + 7 * 86_400),
        Some(12_500),
        "满 7 天那一刻还该作数"
    );
    assert_eq!(
        o.tokens_per_pct("five_hour", t + 600 + 7 * 86_400 + 1),
        None,
        "过了 7 天还作数"
    );
    std::fs::remove_dir_all(&d).ok();
}

/// 额度账读答过真序列化器（判它的各格）。
fn answered(path: Option<&Path>, now: u64) -> serde_json::Value {
    serde_json::to_value(answer_of(path, now)).expect("json")
}

/// ★ E2 用速：两次不同的采样 ⇒ 斜率（点 / 分）；只有一次 · 过了 30 分 · 不涨 ⇒ 没有。
#[test]
fn the_rate_is_the_slope_of_two_recent_samples_in_points_per_minute() {
    let l = Ledger::at(None);
    let own = crate::platform::fs::Own::for_tests();
    let t = 1_800_000_000;
    let reset = t + 18_000;
    record_seen(
        &l,
        &own,
        None,
        "claude-code",
        "q",
        reading_until(0.40, reset),
        t,
    );
    let o = l.entry("claude-code", "q").expect("entry");
    assert_eq!(o.rate("five_hour", t + 10), None, "只有一个采样");
    record_seen(
        &l,
        &own,
        None,
        "claude-code",
        "q",
        reading_until(0.46, reset),
        t + 600,
    );
    let o = l.entry("claude-code", "q").expect("entry");
    // 600 秒涨 6 点 ⇒ 0.6 点 / 分。
    let r = o.rate("five_hour", t + 700).expect("有用速");
    assert!((r - 0.6).abs() < 1e-9, "{r}");
    assert_eq!(
        o.rate("five_hour", t + 600 + 1_801),
        None,
        "涨在 30 分钟以前"
    );
    assert_eq!(o.rate("seven_day", t + 700), None, "没这个窗口");
    let down = Ledger::at(None);
    let own = crate::platform::fs::Own::for_tests();
    record_seen(
        &down,
        &own,
        None,
        "claude-code",
        "q",
        reading_until(0.46, reset),
        t,
    );
    record_seen(
        &down,
        &own,
        None,
        "claude-code",
        "q",
        reading_until(0.40, reset),
        t + 600,
    );
    let o = down.entry("claude-code", "q").expect("entry");
    assert_eq!(o.rate("five_hour", t + 700), None, "不涨");
}

/// ★ 用速照最近 30 分钟里最早一次变的值起算：读数一格一格涨了 25 分钟、最后 3 秒里跳了 3 点（10-30 夜里 y 那一串的样子）
/// ⇒ 0.4 点 / 分，不是最后两次之间的 60 点 / 分；比 30 分钟还早的那几次不算进来。
#[test]
fn the_rate_spans_the_last_half_hour_not_the_last_two_readings() {
    let l = Ledger::at(None);
    let own = crate::platform::fs::Own::for_tests();
    let t = 1_800_000_000;
    let reset = t + 18_000;
    let seen = |used: f64, at: u64| {
        record_seen(
            &l,
            &own,
            None,
            "claude-code",
            "q",
            reading_until(used, reset),
            at,
        );
    };
    seen(0.70, t - 3_600);
    seen(0.75, t - 2_400);
    for (i, u) in [0.80, 0.81, 0.82, 0.83, 0.84, 0.87].into_iter().enumerate() {
        seen(u, t + 300 * i as u64);
    }
    seen(0.90, t + 1_503);
    let o = l.entry("claude-code", "q").expect("entry");
    let r = o.rate("five_hour", t + 1_510).expect("有用速");
    // 0.80（t）→ 0.90（t + 1503）：10 点 / 25.05 分。
    assert!((r - 10.0 / (1_503.0 / 60.0)).abs() < 1e-6, "{r}");
}

fn wins(windows: Vec<QuotaWindow>) -> QuotaReading {
    QuotaReading {
        status: Some(QuotaStatus::Allowed),
        refused: false,
        limiting: None,
        resets_at: None,
        windows,
        overage: None,
    }
}

/// ★ 号的历史：周窗换窗那一下记下旧窗最后读到的用量 ⇒ 周重置时剩几点；5 小时新窗头一次看到的时刻对着重置时刻的
/// 10 分钟格 ⇒ 开窗往哪边取整。盘上那份带着、重开读得回来；同一次换窗内存与落盘两处各并一次也只记一笔；quota-read 不往外给。
#[test]
fn a_turnover_keeps_what_the_week_left_and_which_way_the_5h_grid_rounds() {
    let d = test_home::scratch("history");
    let path = d.join(FILE_NAME);
    let own = crate::platform::fs::Own::issue_data_at(&d);
    let l = Ledger::at(Some(path.clone()));
    let wk = 1_792_792_800; // 10-23 22:00 周窗重置
    let old5 = wk - 600;
    let open = 1_792_843_620; // 10-24 12:07 头一次看到新的 5 小时窗
    let r5 = 1_792_861_800; // 那一窗 17:10 重置
    let see = |w7: QuotaWindow, w5: QuotaWindow, at: u64| {
        record_seen(&l, &own, None, "claude-code", "q", wins(vec![w7, w5]), at);
    };
    see(
        win("seven_day", 0.62, Some(wk)),
        win("five_hour", 0.30, Some(old5)),
        wk - 3600,
    );
    see(
        win("seven_day", 0.01, Some(wk + 7 * 86_400)),
        win("five_hour", 0.30, Some(old5)),
        wk + 300,
    );
    see(
        win("seven_day", 0.02, Some(wk + 7 * 86_400)),
        win("five_hour", 0.01, Some(r5)),
        open,
    );
    let o = l.entry("claude-code", "q").expect("entry");
    assert_eq!(o.weekly_left_at_reset("seven_day"), vec![38.0]);
    assert_eq!(
        o.window_grid("five_hour", 18_000),
        Some(true),
        "12:07 看到 · 17:10 重置 ⇒ 往上取"
    );
    assert_eq!(o.history["seven_day"].ends.len(), 1, "{:?}", o.history);
    assert_eq!(o.history["five_hour"].opens.len(), 1, "{:?}", o.history);
    let again = Ledger::at(Some(path.clone()))
        .entry("claude-code", "q")
        .expect("restart");
    assert_eq!(again.history, o.history, "盘上那份没带上");
    assert!(
        answered(Some(&path), open)["accounts"][0]
            .get("history")
            .is_none(),
        "quota-read 不该带历史"
    );
    std::fs::remove_dir_all(&d).ok();
}

/// ★ 开窗取整往哪边：差（头一次看到 − 格）有一次比 −60 秒还早 ⇒ 往上取；作数的至少 3 次、都不早于格 ⇒ 往下取；
/// 不到 3 次说不出；差 10 分钟以上的那次（隔了好久才看到）不作数。周剩几点留最近 4 次、开窗留最近 8 次。
#[test]
fn the_grid_says_down_only_after_three_close_opens_and_up_on_one_early_one() {
    let l = Ledger::at(None);
    let own = crate::platform::fs::Own::issue_data_at(&test_home::scratch("grid"));
    let base = 1_792_861_800;
    let at = |k: u64| base + k * 36_000;
    let see = |k: u64, late: i64| {
        let r = at(k);
        let seen = (r as i64 - 18_000 + late) as u64;
        record_seen(
            &l,
            &own,
            None,
            "claude-code",
            "q",
            wins(vec![win("five_hour", 0.01, Some(r))]),
            seen,
        );
        l.entry("claude-code", "q").expect("entry")
    };
    see(0, 120);
    see(1, 120);
    assert_eq!(
        see(2, 120).window_grid("five_hour", 18_000),
        None,
        "两次说不出"
    );
    assert_eq!(
        see(3, 900).window_grid("five_hour", 18_000),
        None,
        "隔了 15 分钟才看到的不作数"
    );
    assert_eq!(see(4, 120).window_grid("five_hour", 18_000), Some(false));
    assert_eq!(see(5, -180).window_grid("five_hour", 18_000), Some(true));
    let mut o = see(6, 120);
    for k in 7..14 {
        o = see(k, 120);
    }
    assert_eq!(o.history["five_hour"].opens.len(), 8);
    assert_eq!(o.history["five_hour"].ends.len(), 4);
    assert_eq!(
        o.history["five_hour"].opens.last().map(|x| x.resets),
        Some(at(13)),
        "留的是最近的"
    );
}

// ── 别的一家（Codex）：它自报的两窗进同一本账，事实照它那一家的槽位拼 ─────────────────────

/// 合成的 Codex rollout：几条 `token_count`（旧形 · 没带两窗 · 新形），不放真正文。
const CODEX_ROLLOUT: &str = include_str!("../../../__fixtures__/codex-rollout.rate-limits.jsonl");

/// 夹具里最后一条带两窗的读数此刻（两窗都还没重置）。
const CODEX_NOW: u64 = 1_794_139_300;

/// 照注册表 Codex 那一家的槽位拼一个号的事实（量出来的那两样不问）。
/// 事实里窗口键 `k` 那一窗（没有 ⇒ 判据失败）。
fn win_at<'a>(
    f: &'a crate::accounts::quota::facts::Fact,
    k: &str,
) -> &'a crate::accounts::quota::facts::WinFact {
    f.windows
        .iter()
        .find(|w| w.key == k)
        .unwrap_or_else(|| panic!("没有 {k} 那一窗：{f:?}"))
}

fn codex_fact(o: &Observed, now: u64) -> crate::accounts::quota::facts::Fact {
    let route = crate::agents::route_named("codex").expect("注册表里有 codex 那一家");
    let key = crate::agents::window_key_of(route).expect("codex 那一家说得出窗口键");
    let none_f = |_: &str| None;
    let none_u = |_: &str| None;
    crate::accounts::quota::facts::fact_of(
        &o.account,
        Some(o),
        crate::accounts::quota::facts::Kind::Sub,
        crate::accounts::quota::show::LoginState::Ok,
        None,
        now,
        &key,
        &crate::accounts::quota::facts::Measured {
            rate: &none_f,
            per_pct: &none_u,
            load: &|_| None,
        },
        &|t| t.to_string(),
    )
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// ★ Codex rollout 里最后一条带两窗的 `token_count` ⇒ 记进额度账（家 `codex`）⇒ 照注册表那一家的槽位拼事实：
/// 5 小时 · 周两窗开着，用量 ＝ 它报的百分点、重置 ＝ 它报的时刻；同一个号在 Claude 那一家的账不动。
#[test]
fn codex_reported_windows_land_in_the_same_book_under_codex_and_read_as_two_window_facts() {
    let d = test_home::scratch("codex-windows");
    let own = crate::platform::fs::Own::issue_data_at(&d);
    let (l, _rx) = ringing(Some(d.join(FILE_NAME)));
    record_seen(
        &l,
        &own,
        None,
        "claude-code",
        "q",
        reading(0.42, false),
        100,
    );
    let windows = CODEX_ROLLOUT
        .lines()
        .filter_map(|t| serde_json::from_str::<serde_json::Value>(t).ok())
        .filter_map(|v| crate::agents::codex::record::quota_said(&v))
        .last()
        .expect("夹具里有带两窗的那一条");
    let got = record_probe(&l, &own, "codex", "q", windows, CODEX_NOW).expect("落盘");
    assert_eq!(got.agent, "codex");
    assert_eq!(names(&got), ["300m", "10080m"]);
    assert_eq!(got.window_seen("300m").from, Source::Usage);
    let f = codex_fact(&got, CODEX_NOW);
    let (w5, w7) = (win_at(&f, "5h"), win_at(&f, "7d"));
    assert!(w5.open && w7.open, "{f:?}");
    assert!(close(w5.used, 42.0) && close(w7.used, 13.5), "{f:?}");
    assert_eq!(
        (w5.resets, w7.resets),
        (Some(1_794_150_000), Some(1_794_600_000))
    );
    assert!(f.blocked.is_none(), "{f:?}");
    let claude = l.entry("claude-code", "q").expect("Claude 那一家的账还在");
    assert_eq!(names(&claude), ["five_hour"]);
    assert_eq!(claude.reading.windows[0].used, Some(0.42), "别家的账不动");
    let _ = std::fs::remove_dir_all(&d);
}

/// ★ 中转那一路：Codex 回包带 `x-codex-primary-*` · `x-codex-secondary-*` ⇒ 照注册表 Codex 那一格的读法读 ⇒
/// `record_seen`（中转 `observe` 交的那一口）⇒ 账上家 `codex` 那一条两窗开着、来源回包头。
#[test]
fn codex_reply_headers_land_under_codex_through_the_relay_write_path() {
    let d = test_home::scratch("codex-headers");
    let own = crate::platform::fs::Own::issue_data_at(&d);
    let (l, _rx) = ringing(Some(d.join(FILE_NAME)));
    let route = crate::agents::route_named("codex").expect("注册表里有 codex 那一家");
    let read = crate::agents::quota_read_of(route).expect("codex 那一家读得出回包头里的额度");
    let h = |k: &str, v: &str| (k.to_string(), v.to_string());
    let headers = [
        h("x-codex-primary-used-percent", "42.0"),
        h("x-codex-primary-window-minutes", "300"),
        h("x-codex-primary-reset-at", "1794150000"),
        h("x-codex-secondary-used-percent", "13.5"),
        h("x-codex-secondary-window-minutes", "10080"),
        h("x-codex-secondary-reset-at", "1794600000"),
    ];
    let reading = read(200, &headers, CODEX_NOW).expect("这一族头在 ⇒ 读得出");
    record_seen(&l, &own, Some("s"), "codex", "q", reading, CODEX_NOW);
    let got = l.entry("codex", "q").expect("记在 codex 那一家");
    assert_eq!(names(&got), ["300m", "10080m"]);
    assert_eq!(got.window_seen("10080m").from, Source::Headers);
    let f = codex_fact(&got, CODEX_NOW);
    let (w5, w7) = (win_at(&f, "5h"), win_at(&f, "7d"));
    assert!(w5.open && w7.open, "{f:?}");
    assert!(close(w5.used, 42.0) && close(w7.used, 13.5), "{f:?}");
    assert!(l.entry("claude-code", "q").is_none(), "没有记到别家名下");
    let _ = std::fs::remove_dir_all(&d);
}

/// ★ 一格窗口过了它自己的重置时刻、新读数里没有 ⇒ 合并后不再留（误记进来的一格不变成永久状态）；
/// 没过重置时刻的那一格照留（报用量那一档、这一发没带的窗口都还在）。
#[test]
fn a_window_past_its_own_reset_and_absent_from_the_new_reading_is_not_kept() {
    let d = test_home::scratch("expired-window");
    let own = crate::platform::fs::Own::issue_data_at(&d);
    let path = d.join(FILE_NAME);
    let (l, _rx) = ringing(Some(path.clone()));
    record_seen(
        &l,
        &own,
        None,
        "claude-code",
        "q",
        wins(vec![
            win("five_hour", 0.1, Some(1_000)),
            win("seven_day", 0.27, Some(500)),
            win("seven_day_fable", 0.05, Some(2_000)),
        ]),
        100,
    );
    record_seen(
        &l,
        &own,
        None,
        "claude-code",
        "q",
        wins(vec![win("five_hour", 0.2, Some(1_000))]),
        600,
    );
    let got = l.entry("claude-code", "q").expect("账上有 q");
    assert_eq!(names(&got), ["five_hour", "seven_day_fable"]);
    assert!(!got.trend.contains_key("seven_day"), "{:?}", got.trend);
    assert_eq!(
        names(&on_disk(&path).accounts[0]),
        ["five_hour", "seven_day_fable"]
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// ★ 一窗离开读数之后，它最后几点 · 从哪个来源看到的那一笔再留 7 天（事实判「这号有哪几窗」照它），第 8 天起不留；
/// 盘上与内存里一样。
#[test]
fn a_window_that_left_the_reading_keeps_its_last_sighting_for_seven_days() {
    const DAY: u64 = 86_400;
    let d = test_home::scratch("seen-kept");
    let own = crate::platform::fs::Own::issue_data_at(&d);
    let path = d.join(FILE_NAME);
    let (l, _rx) = ringing(Some(path.clone()));
    let t0 = 1_000;
    let five = |at: u64| wins(vec![win("five_hour", 0.2, Some(at + 3_600))]);
    record_seen(
        &l,
        &own,
        None,
        "claude-code",
        "q",
        wins(vec![
            win("five_hour", 0.1, Some(t0 + 3_600)),
            win("seven_day", 0.27, Some(t0 + 500)),
        ]),
        t0,
    );
    let sighting = WindowSeen {
        at: t0,
        from: Source::Headers,
    };
    // 过了周窗的重置、新读数里没有它 ⇒ 读数里不留，看到过的那一笔留着（第 7 天之内）。
    for now in [t0 + 600, t0 + 7 * DAY] {
        record_seen(&l, &own, None, "claude-code", "q", five(now), now);
        let got = l.entry("claude-code", "q").expect("账上有 q");
        assert_eq!(names(&got), ["five_hour"], "此刻 {now}");
        assert_eq!(
            got.windows_seen.get("seven_day"),
            Some(&sighting),
            "此刻 {now}：{:?}",
            got.windows_seen
        );
        assert_eq!(
            on_disk(&path).accounts[0].windows_seen.get("seven_day"),
            Some(&sighting),
            "盘上 此刻 {now}"
        );
    }
    // 第 8 天起不留。
    let now = t0 + 7 * DAY + 1;
    record_seen(&l, &own, None, "claude-code", "q", five(now), now);
    let got = l.entry("claude-code", "q").expect("账上有 q");
    assert!(
        !got.windows_seen.contains_key("seven_day"),
        "{:?}",
        got.windows_seen
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// ★ 有 30 天窗的号，看到过的那一笔留它的回看期（30 天）：第 10 天还在，第 31 天起不留。
#[test]
fn a_month_window_keeps_its_last_sighting_for_thirty_days() {
    const DAY: u64 = 86_400;
    let d = test_home::scratch("seen-kept-month");
    let own = crate::platform::fs::Own::issue_data_at(&d);
    let (l, _rx) = ringing(Some(d.join(FILE_NAME)));
    let codex = crate::agents::codex::AGENT_KIND;
    let t0 = 1_000;
    let five = |at: u64| wins(vec![win("300m", 0.2, Some(at + 3_600))]);
    record_seen(
        &l,
        &own,
        None,
        codex,
        "q",
        wins(vec![
            win("300m", 0.1, Some(t0 + 3_600)),
            win("43200m", 0.27, Some(t0 + 500)),
        ]),
        t0,
    );
    let sighting = WindowSeen {
        at: t0,
        from: Source::Headers,
    };
    for now in [t0 + 600, t0 + 10 * DAY, t0 + 30 * DAY] {
        record_seen(&l, &own, None, codex, "q", five(now), now);
        let got = l.entry(codex, "q").expect("账上有 q");
        assert_eq!(names(&got), ["300m"], "此刻 {now}");
        assert_eq!(
            got.windows_seen.get("43200m"),
            Some(&sighting),
            "此刻 {now}：{:?}",
            got.windows_seen
        );
    }
    let now = t0 + 30 * DAY + 1;
    record_seen(&l, &own, None, codex, "q", five(now), now);
    let got = l.entry(codex, "q").expect("账上有 q");
    assert!(
        !got.windows_seen.contains_key("43200m"),
        "{:?}",
        got.windows_seen
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// ★ 显示（`quota-read` 的底）每号那几窗照事实的证据判（回看期里看到过的都在、过了重置的照出好让显示写「未读到」；
/// 最近一份报用量是全集，比它早的回包头里有、它没列的那一窗不出）。
#[test]
fn quota_read_shows_the_windows_the_evidence_has() {
    let d = test_home::scratch("evidence-windows");
    let own = crate::platform::fs::Own::issue_data_at(&d);
    let path = d.join(FILE_NAME);
    let (l, _rx) = ringing(Some(path.clone()));
    record_seen(
        &l,
        &own,
        None,
        "claude-code",
        "q",
        wins(vec![
            win("five_hour", 0.1, Some(10_000)),
            win("seven_day", 0.27, Some(5_000)),
        ]),
        100,
    );
    record_seen(
        &l,
        &own,
        None,
        "claude-code",
        "q",
        wins(vec![win("five_hour", 0.2, Some(10_000))]),
        600,
    );
    for now in [1_000, 6_000] {
        let read = answer_of(Some(&path), now);
        assert_eq!(
            names(&read.accounts[0]),
            ["five_hour", "seven_day"],
            "此刻 {now}"
        );
    }
    // 报用量只列周窗 ⇒ 比它早的回包头里的 5 小时不出。
    record_probe(
        &l,
        &own,
        "claude-code",
        "q",
        vec![win("seven_day", 0.3, Some(900_000))],
        700,
    )
    .expect("落得下");
    let read = answer_of(Some(&path), 1_000);
    assert_eq!(names(&read.accounts[0]), ["seven_day"]);
    let _ = std::fs::remove_dir_all(&d);
}

/// ★ 到点重读没成那一记：带几点 · 第几次 · 为什么，连着没成次数往上加；读到那一窗的新数 ⇒ 那一窗不再记着没成、这一记一起消。
#[test]
fn a_reread_miss_carries_when_how_often_and_why_and_goes_with_a_fresh_reading() {
    let d = test_home::scratch("reread-miss");
    let path = d.join(FILE_NAME);
    let own = crate::platform::fs::Own::issue_data_at(&d);
    let l = Ledger::at(Some(path.clone()));
    let t = 1_800_003_600;
    record_probe(
        &l,
        &own,
        "claude-code",
        "q",
        vec![win("five_hour", 0.45, Some(t))],
        200,
    )
    .expect("落盘");
    let failed: BTreeMap<String, u64> = [("five_hour".to_string(), t)].into();
    record_reread_failed(
        &l,
        &own,
        "claude-code",
        "q",
        failed.clone(),
        RereadWhy::Login,
        300,
    )
    .expect("落盘");
    let o = on_disk(&path).accounts.remove(0);
    assert!(o.reread_failed_for("five_hour", Some(t)));
    assert_eq!(
        o.reread_miss,
        Some(RereadMiss {
            at: 300,
            tries: 1,
            why: RereadWhy::Login
        })
    );
    record_reread_failed(
        &l,
        &own,
        "claude-code",
        "q",
        failed,
        RereadWhy::Unreachable,
        900,
    )
    .expect("落盘");
    let o = on_disk(&path).accounts.remove(0);
    assert_eq!(
        o.reread_miss,
        Some(RereadMiss {
            at: 900,
            tries: 2,
            why: RereadWhy::Unreachable
        }),
        "连着没成往上加"
    );
    // 读到了那一窗的新数（新的重置时刻）⇒ 没成那几记都消。
    record_probe(
        &l,
        &own,
        "claude-code",
        "q",
        vec![win("five_hour", 0.01, Some(t + 18_000))],
        1_000,
    )
    .expect("落盘");
    let o = on_disk(&path).accounts.remove(0);
    assert!(o.reread_failed.is_empty());
    assert_eq!(o.reread_miss, None);
}

// ── 看见时刻只记内存（6 小时落一次 ＋ 退出一次）────────────────────────────

/// ★ 没落的那一条在别的路落过更新的之后不再算数：被拒 ⇒ 只差看见时刻（没落）⇒ 官方客户端报了更晚的用量（清掉被拒）⇒
/// 退出冲刷不把旧的被拒写回盘上。
#[test]
fn a_later_probe_supersedes_what_was_pending() {
    let d = test_home::scratch("seenprobe");
    let path = d.join(FILE_NAME);
    let own = crate::platform::fs::Own::issue_data_at(&d);
    own.arm_write_back();
    flush_seen_at_exit(&own);
    let (l, _rx) = ringing(Some(path.clone()));
    for at in [1_000, 1_100] {
        record_seen(&l, &own, None, "claude-code", "q", reading(1.0, true), at);
    }
    assert!(on_disk(&path).accounts[0].reading.refused);
    record_probe(
        &l,
        &own,
        "claude-code",
        "q",
        reading(0.5, false).windows,
        1_200,
    )
    .expect("落");
    assert!(
        !on_disk(&path).accounts[0].reading.refused,
        "官方客户端那一份清掉被拒"
    );
    assert_eq!(
        on_disk(&path).accounts[0].reading.windows[0].used,
        Some(0.5),
        "被拒那一份带的用量不当底：官方客户端更晚那一份照收"
    );
    own.flush_write_back();
    assert!(
        !on_disk(&path).accounts[0].reading.refused,
        "退出冲刷不把旧的被拒写回"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// 盘上那份换过几回（原子替换 ⇒ 戳变；只数次数，不看墙钟）。
struct Writes {
    path: PathBuf,
    seen: Option<crate::platform::fs::Stamp>,
    n: u32,
}

impl Writes {
    fn new(path: &std::path::Path) -> Self {
        Self {
            path: path.to_path_buf(),
            seen: Ro::stamp(path),
            n: 0,
        }
    }
    fn tick(&mut self) -> u32 {
        let now = Ro::stamp(&self.path);
        if now != self.seen {
            self.n += 1;
        }
        self.seen = now;
        self.n
    }
}

/// ★ 显示不变连记 N 次、都不满 6 小时 ⇒ 盘上一次不写，`quota-read` 照样读到最新时刻；满 6 小时的下一次 ⇒ 写一次；
/// 再攒几笔，登过退出口的写回器冲刷 ⇒ 写一次、盘上是最新时刻，再冲刷 ⇒ 不写；显示变了 ⇒ 当场写。
#[test]
fn seen_only_readings_stay_in_memory_until_six_hours_or_exit() {
    let d = test_home::scratch("seenflush");
    let path = d.join(FILE_NAME);
    let own = crate::platform::fs::Own::issue_data_at(&d);
    own.arm_write_back();
    flush_seen_at_exit(&own);
    let (l, _rx) = ringing(Some(path.clone()));
    let t0 = 1_000;
    record_seen(&l, &own, None, "claude-code", "q", reading(0.42, false), t0);
    let mut w = Writes::new(&path);
    for i in 1..=50u64 {
        record_seen(
            &l,
            &own,
            None,
            "claude-code",
            "q",
            reading(0.4204, false),
            t0 + i * 400,
        );
    }
    assert_eq!(w.tick(), 0, "只差看见时刻 ⇒ 一次不写");
    assert_eq!(on_disk(&path).accounts[0].seen_at, t0);
    assert_eq!(
        answer_of(Some(&path), t0 + 50 * 400).accounts[0].seen_at,
        t0 + 50 * 400,
        "同一进程读得到没落的时刻"
    );
    record_seen(
        &l,
        &own,
        None,
        "claude-code",
        "q",
        reading(0.4204, false),
        t0 + SEEN_FLUSH,
    );
    assert_eq!(w.tick(), 1, "满 6 小时的下一次 ⇒ 落一次");
    assert_eq!(on_disk(&path).accounts[0].seen_at, t0 + SEEN_FLUSH);
    let last = t0 + SEEN_FLUSH + 3 * 60;
    for t in [t0 + SEEN_FLUSH + 60, t0 + SEEN_FLUSH + 120, last] {
        record_seen(
            &l,
            &own,
            None,
            "claude-code",
            "q",
            reading(0.4204, false),
            t,
        );
    }
    assert_eq!(w.tick(), 1);
    own.flush_write_back();
    assert_eq!(w.tick(), 2, "退出冲刷 ⇒ 落一次");
    assert_eq!(on_disk(&path).accounts[0].seen_at, last);
    own.flush_write_back();
    assert_eq!(w.tick(), 2, "没攒着的 ⇒ 不写");
    record_seen(
        &l,
        &own,
        None,
        "claude-code",
        "q",
        reading(0.43, false),
        last + 1,
    );
    assert_eq!(w.tick(), 3, "显示变了 ⇒ 当场写");
    let _ = std::fs::remove_dir_all(&d);
}

// ── 同一窗里读数不倒退 ────────────────────────────────────────────────

/// ★ 同一窗（重置时刻不变）里用量只增不减：几个会话同时发、回包后发先到 ⇒ 先到 0.45 后到 0.44，账上 · 盘上仍是 0.45、
/// 走势不多一步、不推；再到 0.47 ⇒ 照 0.47、走势多一步（0.45）；官方客户端报一份同窗更小的 ⇒ 仍取大；
/// 换窗后 0.02 ⇒ 照 0.02、走势从新窗起。
#[test]
fn a_smaller_reading_in_the_same_window_never_takes_the_usage_back() {
    let d = test_home::scratch("monotone");
    let path = d.join(FILE_NAME);
    let own = crate::platform::fs::Own::issue_data_at(&d);
    let (l, mut rx) = ringing(Some(path.clone()));
    let t = 1_800_000_000;
    let reset = t + 18_000;
    let used = |o: &Observed| o.reading.windows[0].used;
    let seen = |u: f64, r: u64, at: u64| {
        record_seen(&l, &own, None, "claude-code", "q", reading_until(u, r), at);
    };
    seen(0.45, reset, t);
    rx.mark_unchanged();
    seen(0.44, reset, t);
    seen(0.44, reset, t + 7);
    let mem = l.entry("claude-code", "q").expect("有");
    assert_eq!(used(&mem), Some(0.45), "同一窗里更小的那份把用量往回拉了");
    assert_eq!(used(&on_disk(&path).accounts[0]), Some(0.45));
    assert_eq!(
        mem.trend["five_hour"],
        Trend {
            since: t,
            steps: Vec::new()
        },
        "往下的一步记进了走势"
    );
    assert!(!rx.has_changed().expect("通道在"), "读数没动却推了");
    seen(0.47, reset, t + 60);
    let mem = l.entry("claude-code", "q").expect("有");
    assert_eq!(used(&mem), Some(0.47));
    assert_eq!(
        mem.trend["five_hour"],
        Trend {
            since: t + 60,
            steps: vec![Sample {
                used: 0.45,
                since: t
            }]
        }
    );
    assert!(rx.has_changed().expect("通道在"), "真涨了要推");
    // 官方客户端那一份同窗、看到得更晚、却更小 ⇒ 仍取大；几点 · 从哪看到照它。
    let got = record_probe(
        &l,
        &own,
        "claude-code",
        "q",
        vec![win("five_hour", 0.46, Some(reset))],
        t + 70,
    )
    .expect("落");
    assert_eq!(used(&got), Some(0.47), "官方客户端那一份把用量往回拉了");
    assert_eq!(
        got.window_seen("five_hour"),
        WindowSeen {
            at: t + 70,
            from: Source::Usage
        }
    );
    assert_eq!(got.trend["five_hour"].steps.len(), 1);
    // 换窗 ⇒ 照新来的。
    seen(0.02, reset + 18_000, t + 18_100);
    let mem = l.entry("claude-code", "q").expect("有");
    assert_eq!(used(&mem), Some(0.02), "换了窗还取大");
    assert_eq!(
        mem.trend["five_hour"],
        Trend {
            since: t + 18_100,
            steps: Vec::new()
        }
    );
    assert_eq!(used(&on_disk(&path).accounts[0]), Some(0.02));
    let _ = std::fs::remove_dir_all(&d);
}

/// ★ 盘上别的进程写了同一窗更大的一份、本进程内存里是看到得更晚却更小的那份 ⇒ 并进来取大（谁看到得晚不作数）；
/// 本进程再落一笔也不把盘上那份往回拉。
#[test]
fn a_larger_reading_from_another_writer_is_kept_even_if_seen_earlier() {
    let d = test_home::scratch("monotone2");
    let path = d.join(FILE_NAME);
    let own = crate::platform::fs::Own::issue_data_at(&d);
    let t = 1_800_000_000;
    let reset = t + 18_000;
    let resident = Ledger::at(Some(path.clone()));
    record_seen(
        &resident,
        &own,
        None,
        "claude-code",
        "q",
        reading_until(0.30, reset),
        t,
    );
    // 另一个进程：看到得更早（时钟有先后）却更大。
    let other = Ledger::at(Some(path.clone()));
    record_probe(
        &other,
        &own,
        "claude-code",
        "q",
        vec![win("five_hour", 0.36, Some(reset))],
        t - 5,
    )
    .expect("落");
    assert_eq!(
        on_disk(&path).accounts[0].reading.windows[0].used,
        Some(0.36),
        "盘上那份没取大"
    );
    // 走势：此刻这个值（0.36）头一次看到在 t - 5；0.30 是在它之后才看到的错位读数，不算一步。
    assert_eq!(
        on_disk(&path).accounts[0].trend["five_hour"],
        Trend {
            since: t - 5,
            steps: Vec::new()
        },
        "收下更大的用量时走势没跟上"
    );
    let mem = resident.entry("claude-code", "q").expect("有");
    assert_eq!(
        mem.reading.windows[0].used,
        Some(0.36),
        "内存那份没并进更大的"
    );
    record_seen(
        &resident,
        &own,
        None,
        "claude-code",
        "q",
        reading_until(0.31, reset),
        t + 10,
    );
    assert_eq!(
        on_disk(&path).accounts[0].reading.windows[0].used,
        Some(0.36)
    );
    let _ = std::fs::remove_dir_all(&d);
}
