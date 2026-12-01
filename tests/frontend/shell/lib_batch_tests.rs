//! # 要求住址：`INVARIANTS §28`（远端行带 origin）＋（记录解释只住后端）
//!
//! 核原文：`INVARIANTS §28` 逐字「上 wire（每条远端行带 `origin`）」—— 远端行带那台的名字；
//! 「前端不许从流上攒全会话事实」连同记录解释搬进后端之后：进不进界面、`cwd` 都是后端给的成品，
//! `lib.rs::batch_to_payloads` 只组载荷、原样转交（没有成品的行照占号、不出 payload）。〔JA1 点址 2026-09-24 · MOD 改写 09-28〕

use super::*;
use std::path::PathBuf;

/// 一行（后端给的成品：`message` 缺 ＝ 不进界面）。
fn jline(
    session_id: &str,
    seq: u64,
    message: Option<&str>,
    cwd: Option<&str>,
) -> stream_source::JsonlLine {
    stream_source::JsonlLine {
        session_id: session_id.to_string(),
        path: PathBuf::from("/tmp/projects/proj/s-abc.jsonl"),
        seq,
        record: message.map(|m| {
            crate::ui_contract::RecordBody::from_json(m.to_string()).expect("成品是 JSON")
        }),
        cwd: cwd.map(str::to_string),
        end: None,
        rid: None,
        catch_up: false,
        cells: Vec::new(),
    }
}

/// batch_to_payloads：有成品的才出 payload、成品与 `cwd` 原样转交、seq/session_id 透传；没成品的照占号不出。
#[test]
fn only_lines_with_a_product_become_payloads_and_the_product_passes_through() {
    let user = r#"{"agent":"claude","id":"u-1","t":"said","who":{"speaker":{"kind":"human"},"text":"hi"},"blocks":[{"type":"text","text":"hi"}]}"#;
    let lines = vec![
        jline("s-abc", 5, Some(user), Some("/home/me/proj")),
        jline("s-abc", 6, None, None),
    ];
    let payloads = batch_to_payloads(
        lines,
        &crate::origin::Origin::local(),
        &mut SkipRuns::default(),
    );
    assert_eq!(payloads.len(), 1, "只应保留有成品的那 1 条");
    assert_eq!(payloads[0].seq, 5, "seq 必须原样透传");
    assert_eq!(payloads[0].session_id, "s-abc", "session_id 必须原样透传");
    assert_eq!(
        payloads[0].cwd.as_deref(),
        Some("/home/me/proj"),
        "cwd 是后端给的，原样带"
    );
    assert_eq!(
        payloads[0].record.0.get(),
        user,
        "成品原样转交（一个字节都不改）"
    );
    let wire = serde_json::to_string(&payloads[0]).unwrap();
    assert!(
        wire.contains(&format!("\"record\":{user}")),
        "序列化时成品原样嵌进去：{wire}"
    );
}

/// 每条 payload 都带那台：本机逐字 `"<local>"`，远端是那台的名字（远端 Tab 标题前缀用）。线上恒有这一格，界面不补「缺 ＝ 本机」。
#[test]
fn every_payload_names_its_machine_on_the_wire() {
    for (origin, want) in [
        (crate::origin::Origin::local(), "<local>"),
        (crate::origin::Origin::named("pi".to_string()), "pi"),
    ] {
        let lines = vec![jline("s", 0, Some(r#"{"type":"user"}"#), None)];
        let payloads = batch_to_payloads(lines, &origin, &mut SkipRuns::default());
        assert_eq!(payloads.len(), 1);
        let wire = serde_json::to_value(&payloads[0]).unwrap();
        assert_eq!(
            wire["origin"],
            serde_json::json!(want),
            "那台的名字原样上线：{wire}"
        );
    }
}

/// 〔RENDER2 · 「要封顶得有后端的保证 ……」· 「不可显示的行照占 seq 却不发 payload，
/// 每一处都在集合里留一个洞」〕每条 payload 的 `skipped_from` == 它之前**连着见过**的不可显示那一段的起点（跨批照认；
/// 行号断过 / 别的会话不混）。期望表手写（异源）。
#[test]
fn every_payload_says_the_undisplayable_run_right_before_it() {
    let user = Some(r#"{"type":"user"}"#);
    let mut runs = SkipRuns::default();
    let origin = crate::origin::Origin::local();
    let first = batch_to_payloads(
        vec![
            jline("s", 0, None, None),
            jline("s", 1, user, None), // 前面 [0,1) 连着见过
            jline("s", 2, None, None),
            jline("s", 3, None, None), // 解析不出也照占号（后端同样不给成品）
        ],
        &origin,
        &mut runs,
    );
    let second = batch_to_payloads(
        vec![
            jline("t", 7, None, None),
            jline("s", 4, user, None), // 跨批：[2,4)
            jline("s", 6, user, None), // 5 没见过 ⇒ 不认
            jline("s", 7, None, None),
            jline("s", 8, user, None), // [7,8)
            jline("t", 8, user, None), // 别的会话自己那一段 [7,8)
        ],
        &origin,
        &mut runs,
    );
    let got: Vec<(u64, Option<u64>)> = first
        .iter()
        .chain(&second)
        .map(|p| (p.seq, p.skipped_from))
        .collect();
    assert_eq!(
        got,
        vec![
            (1, Some(0)),
            (4, Some(2)),
            (6, None),
            (8, Some(7)),
            (8, Some(7))
        ]
    );
}

/// ★ 补历史（旁路快照：开页时 / 那台晚连上时把已有的记录补过来）与刚写进来的分开说：载荷带 `catch_up`。
/// 界面据它不把旧记录里人说过的话当成「刚敲的」（不自动跟到那个 tab，起页时 tab 乱跳）；
/// 刚写进来的照旧不带（线上形状与原来逐字相同）。
#[test]
fn a_catch_up_line_says_so_on_the_payload_and_a_live_one_does_not() {
    let user = r#"{"agent":"claude","id":"u-1","t":"said","who":{"speaker":{"kind":"human"},"text":"hi"},"blocks":[]}"#;
    let mut old = jline("s-abc", 3, Some(user), None);
    old.catch_up = true;
    let live = jline("s-abc", 4, Some(user), None);
    let payloads = batch_to_payloads(
        vec![old, live],
        &crate::origin::Origin::local(),
        &mut SkipRuns::default(),
    );
    assert_eq!(
        payloads.iter().map(|p| p.catch_up).collect::<Vec<_>>(),
        [true, false]
    );
    let wire: Vec<String> = payloads
        .iter()
        .map(|p| serde_json::to_string(p).unwrap())
        .collect();
    assert!(wire[0].contains("\"catch_up\":true"), "{}", wire[0]);
    assert!(!wire[1].contains("catch_up"), "{}", wire[1]);
}

/// ★ 读记录时插件给这一行附的格（后端 `record_cells`）原样带上载荷；没有格的照旧不带这一格（线上形状与原来逐字相同）。
#[test]
fn row_cells_ride_on_the_payload_and_none_leaves_no_key() {
    use cmd_wire::sessions::record::cells::RecordCell;
    use cmd_wire::translate::{CellState, TranslateAt, TranslateCell};
    let reply = r#"{"agent":"claude","id":"r-1","t":"reply","blocks":[],"autoReply":false}"#;
    let cell = RecordCell::Translate(vec![TranslateCell {
        id: "r-1".into(),
        at: TranslateAt::Prose { b: 0, s: 0 },
        state: CellState::Same,
    }]);
    let mut with = jline("s-abc", 3, Some(reply), None);
    with.cells = vec![cell.clone()];
    let without = jline("s-abc", 4, Some(reply), None);
    let payloads = batch_to_payloads(
        vec![with, without],
        &crate::origin::Origin::local(),
        &mut SkipRuns::default(),
    );
    assert_eq!(payloads[0].cells, vec![cell]);
    let wire: Vec<String> = payloads
        .iter()
        .map(|p| serde_json::to_string(p).unwrap())
        .collect();
    assert!(
        wire[0].contains("\"cells\":[{\"plugin\":\"translate\""),
        "{}",
        wire[0]
    );
    assert!(!wire[1].contains("cells"), "{}", wire[1]);
}

/// 一行的末字节原样带上载荷（界面从开页那一批里最老那一行的末字节要尾段那一截的骨架索引）；说不准的照旧省略。
#[test]
fn a_line_end_byte_rides_on_the_payload_and_an_unknown_one_is_left_out() {
    let user = r#"{"agent":"claude","id":"u-1","t":"said","who":{"speaker":{"kind":"human"},"text":"hi"},"blocks":[]}"#;
    let mut known = jline("s-abc", 3, Some(user), None);
    known.end = Some(4096);
    let unknown = jline("s-abc", 4, Some(user), None);
    let payloads = batch_to_payloads(
        vec![known, unknown],
        &crate::origin::Origin::local(),
        &mut SkipRuns::default(),
    );
    assert_eq!(
        payloads.iter().map(|p| p.end).collect::<Vec<_>>(),
        [Some(4096), None]
    );
    let wire: Vec<String> = payloads
        .iter()
        .map(|p| serde_json::to_string(p).unwrap())
        .collect();
    assert!(wire[0].contains("\"end\":4096"), "{}", wire[0]);
    assert!(!wire[1].contains("\"end\""), "{}", wire[1]);
}
