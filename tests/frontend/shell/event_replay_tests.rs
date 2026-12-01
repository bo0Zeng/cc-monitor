use super::*;

/// 用 path 字段携带 idx 给测试用（记录体对 monitor 是不透明的成品，这里给一个结构占位）。
/// P5.1：seq 也用 idx，方便排序断言。
fn payload(sid: &str, idx: usize) -> JsonlLinePayload {
    JsonlLinePayload {
        session_id: sid.to_string(),
        cwd: None,
        path: format!("/fake/{sid}/{idx}.jsonl"),
        seq: idx as u64,
        origin: crate::origin::Origin::local(),
        record: crate::ui_contract::RecordBody::from_json("{}".into()).unwrap(),
        skipped_from: None,
        end: None,
        rid: None,
        catch_up: false,
        cells: Vec::new(),
    }
}

fn idx_of(p: &JsonlLinePayload) -> usize {
    let path = &p.path;
    let last = path.rsplit('/').next().unwrap();
    last.trim_end_matches(".jsonl").parse().unwrap()
}

// === Batch5-F19：build_priority_chunks ===

#[test]
fn priority_chunks_put_priority_session_first_no_loss_no_dup() {
    // s1 与 s2 交错各 700 条（> CHUNK_SIZE=600，两组都会切多块）
    let mut snapshot = Vec::new();
    for i in 0..700 {
        snapshot.push(payload("s1", i * 2));
        snapshot.push(payload("s2", i * 2 + 1));
    }
    let chunks = build_priority_chunks(snapshot.clone(), Some("s2"));
    let flat: Vec<&JsonlLinePayload> = chunks.iter().flatten().collect();
    assert_eq!(flat.len(), 1400, "no loss");
    // 前 700 条全是 s2（priority 组整体在前）
    assert!(flat[..700].iter().all(|p| p.session_id == "s2"));
    assert!(flat[700..].iter().all(|p| p.session_id == "s1"));
    // 组内末块先发：priority 组第一块的首元素 idx 大于最后一块的首元素 idx
    let first_chunk_first = idx_of(&chunks[0][0]);
    let pri_chunk_count = chunks
        .iter()
        .take_while(|c| c[0].session_id == "s2")
        .count();
    let last_pri_first = idx_of(&chunks[pri_chunk_count - 1][0]);
    assert!(
        first_chunk_first > last_pri_first,
        "newest-first within priority group"
    );
    // rest 组同样末块先发（审计 S3：只验 pri 组会漏掉 rest 组改正序的回归）
    let first_rest_first = idx_of(&chunks[pri_chunk_count][0]);
    let last_rest_first = idx_of(&chunks[chunks.len() - 1][0]);
    assert!(
        first_rest_first > last_rest_first,
        "newest-first within rest group"
    );
    // 去重校验：uuid 级不重复（用 (sid, seq) 对）
    let mut seen = std::collections::HashSet::new();
    for p in &flat {
        assert!(seen.insert((p.session_id.clone(), p.seq)), "no dup");
    }
}

#[test]
fn priority_none_or_miss_equals_plain_build_chunks() {
    let snapshot: Vec<JsonlLinePayload> = (0..1500).map(|i| payload("s1", i)).collect();
    let plain = build_chunks(&snapshot);
    let none = build_priority_chunks(snapshot.clone(), None);
    let miss = build_priority_chunks(snapshot.clone(), Some("nope"));
    let key = |cs: &Vec<Vec<JsonlLinePayload>>| -> Vec<Vec<u64>> {
        cs.iter()
            .map(|c| c.iter().map(|p| p.seq).collect())
            .collect()
    };
    assert_eq!(key(&none), key(&plain), "None → 等价 build_chunks");
    assert_eq!(key(&miss), key(&plain), "sid 不命中 → 退化等价");
}

#[test]
fn build_chunks_small_history_single_chunk() {
    // 50 条 < CHUNK_SIZE → 全进单块
    let payloads: Vec<_> = (0..50).map(|i| payload("s1", i)).collect();
    let chunks = build_chunks(&payloads);
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].len(), 50);
}

#[test]
fn build_chunks_large_history_splits_by_chunk_size() {
    let payloads: Vec<_> = (0..3000).map(|i| payload("s1", i)).collect();
    let chunks = build_chunks(&payloads);
    // 3000 / 600 = 5 块
    assert_eq!(chunks.len(), 5);
    let total: usize = chunks.iter().map(|c| c.len()).sum();
    assert_eq!(total, 3000);
}

#[test]
fn build_chunks_emits_newest_first() {
    // P5.4 关键：chunks[0] 应当是 input 末段（最新），chunks[N-1] 是 input 头段（最老）。
    // 末块先发 → 前端 timeline 按 seq 自动放，UI 上用户立刻看到最新内容。
    let payloads: Vec<_> = (0..1500).map(|i| payload("s1", i)).collect();
    let chunks = build_chunks(&payloads);
    // chunks[0] 应该含 idx 900..1500（最新 600 条）
    assert_eq!(chunks[0].len(), 600);
    assert_eq!(idx_of(&chunks[0][0]), 900);
    assert_eq!(idx_of(&chunks[0][599]), 1499);
    // chunks 末块应该含 idx 0..300（最老 300 条）
    let last_chunk = chunks.last().unwrap();
    assert_eq!(idx_of(&last_chunk[0]), 0);
}

#[test]
fn build_chunks_preserves_input_order_within_chunks() {
    // chunk 内顺序 = 输入顺序的连续片段，前端按 seq 排即可还原全局序。
    let payloads: Vec<_> = (0..500).map(|i| payload("s1", i)).collect();
    let chunks = build_chunks(&payloads);
    // 反向拼接（块倒序 + 块内升序）= 完整时间序
    let mut reordered: Vec<&JsonlLinePayload> = Vec::new();
    for c in chunks.iter().rev() {
        for p in c {
            reordered.push(p);
        }
    }
    for (i, p) in reordered.iter().enumerate() {
        assert_eq!(
            idx_of(p),
            i,
            "block-reversed order should match input at {i}"
        );
    }
}

// ═══════════════════════════════════════════════════════════════════════
// 一档容量：**每个**会话只留尾巴（原两档：接上骨架的留尾巴、其余不设上限）。
//
// 要求：「⇒ **级 3 是判据**：任何一个订阅侧缓冲都要有上界，满了必须落级 1 或级 2，
// **不许静默堆**」。丢掉的正文前端按字节（骨架）或按行号（`read_session_lines`）要得回来 ⇒ 这一档是级 2。
// ═══════════════════════════════════════════════════════════════════════

fn seqs_of(replay: &EventReplay, sid: &str) -> Vec<u64> {
    let mut v: Vec<u64> = replay
        .inner
        .lock()
        .tails
        .iter()
        .filter(|(k, _)| k.1 == sid)
        .flat_map(|(_, t)| t.lines.iter().map(|p| p.seq))
        .collect();
    v.sort_unstable();
    v
}

/// ★ R1：**不登记任何东西**的会话也有上界 —— 长到 `KEEP + SLACK` 不修，再来一条修回 `KEEP`（摊还）；读数跟着走。
#[test]
fn every_session_is_trimmed_back_to_keep_after_the_slack() {
    let replay = EventReplay::new();
    let upto = REPLAY_TAIL_KEEP + TRIM_SLACK;
    let batch: Vec<_> = (0..upto).map(|i| payload("s", i)).collect();
    push_and_trim(&mut replay.inner.lock(), &batch);
    assert_eq!(seqs_of(&replay, "s").len(), upto, "余量之内不修");
    push_and_trim(&mut replay.inner.lock(), &[payload("s", upto)]);
    let got = seqs_of(&replay, "s");
    assert_eq!(got.len(), REPLAY_TAIL_KEEP);
    assert_eq!(*got.first().unwrap(), (upto + 1 - REPLAY_TAIL_KEEP) as u64);
    assert_eq!(*got.last().unwrap(), upto as u64);
    assert_eq!(
        replay.stats(),
        ReplayStats {
            history_len: REPLAY_TAIL_KEEP,
            sessions: 1,
            trimmed_total: (TRIM_SLACK + 1) as u64,
            held_bytes: replay.inner.lock().held_bytes,
        }
    );
}

/// ★ R1：长到多长都不越过 `KEEP + SLACK`（原来「没骨架的会话」这里是 `KEEP × 3` 条原样留着）。
#[test]
fn no_session_ever_holds_more_than_keep_plus_slack() {
    let replay = EventReplay::new();
    for i in 0..REPLAY_TAIL_KEEP * 5 {
        push_and_trim(&mut replay.inner.lock(), &[payload("free", i)]);
        assert!(
            seqs_of(&replay, "free").len() <= REPLAY_TAIL_KEEP + TRIM_SLACK,
            "第 {i} 行之后越界"
        );
    }
    assert!(replay.stats().trimmed_total > 0);
}

/// 🔴 R1：按 seq 留尾巴，不按到达序：快照是尾部优先（尾块先到、头块后到）⇒ 留下的恰是 seq 最高的那些；
/// 修剪之后才到的头段（seq 低于最低留存）**不进缓冲**；别的会话一条不动。
#[test]
fn the_highest_seqs_are_kept_even_when_the_tail_arrived_first() {
    let replay = EventReplay::new();
    let n = REPLAY_TAIL_KEEP * 2;
    let tail_first: Vec<_> = (REPLAY_TAIL_KEEP..n)
        .chain(0..REPLAY_TAIL_KEEP)
        .map(|i| payload("s", i))
        .collect();
    push_and_trim(&mut replay.inner.lock(), &[payload("other", 0)]);
    // 逐行进（修剪在每一次进账的末尾判；一批之内会暂时越过上界，越过的量 ≤ 那一批的条数）
    for p in &tail_first {
        push_and_trim(&mut replay.inner.lock(), std::slice::from_ref(p));
    }
    let want: Vec<u64> = (REPLAY_TAIL_KEEP as u64..n as u64).collect();
    assert_eq!(seqs_of(&replay, "s"), want);
    assert_eq!(seqs_of(&replay, "other"), vec![0], "别的会话一条不动");
    // 头段前 `SLACK + 1` 条进过缓冲、随那次修剪丢掉；其余 `KEEP − SLACK − 1` 条到的时候已在最低留存之下，没进过。
    assert_eq!(replay.stats().trimmed_total, (TRIM_SLACK + 1) as u64);
    // 最低留存之上的新行照进（实时追加）
    push_and_trim(&mut replay.inner.lock(), &[payload("s", n)]);
    assert_eq!(seqs_of(&replay, "s").last().copied(), Some(n as u64));
}

/// 一行带 `n` 字节正文、记在 `origin` 那台名下。
fn sized(origin: &crate::origin::Origin, sid: &str, idx: usize, n: usize) -> JsonlLinePayload {
    let mut p = payload(sid, idx);
    p.origin = origin.clone();
    p.record = crate::ui_contract::RecordBody::from_json(format!("\"{}\"", "x".repeat(n))).unwrap();
    p
}

/// ★ C2：会话再多，总留存也不越过上限（满了整条丢最久没进过行的会话；丢掉的正文界面按行号取回）。
#[test]
fn total_retention_stays_under_the_cap_however_many_sessions() {
    let replay = EventReplay::new();
    replay.inner.lock().held_cap = 20_000;
    for s in 0..200 {
        let batch: Vec<_> = (0..10)
            .map(|i| sized(&local(), &format!("s{s}"), i, 100))
            .collect();
        hold(&mut replay.inner.lock(), replay.book, &batch);
        let inner = replay.inner.lock();
        assert!(
            inner.held_bytes <= 20_000,
            "第 {s} 个会话之后总留存 {} 越过上限",
            inner.held_bytes
        );
        let sum: usize = inner.tails.values().map(|t| t.bytes).sum();
        assert_eq!(sum, inner.held_bytes, "总账与各条之和对不上");
    }
    let st = replay.stats();
    assert!(
        st.sessions < 200 && st.sessions > 0,
        "该丢的没丢 / 丢光了：{st:?}"
    );
    assert!(!seqs_of(&replay, "s199").is_empty(), "刚进过行的那条被丢了");
    assert!(seqs_of(&replay, "s0").is_empty(), "最久没进过行的那条还在");
}

/// C2：满了先丢已经不活的会话（成品缓存说已结束 / 可重连），活的哪怕更久没进过行也后丢。
#[test]
fn when_full_sessions_that_are_not_live_go_first() {
    let mut peer = face_core::book::SessionBook::default();
    let book: &'static parking_lot::RwLock<crate::session_book::Book> =
        Box::leak(Box::new(parking_lot::RwLock::new(Default::default())));
    let mut r = EventReplay::new();
    r.book = book;
    r.inner.lock().held_cap = 3_000;
    told_local(
        book,
        &mut peer,
        cmd_wire::frame::Frame::SessionAdded(crate::frame_fixtures::session_added(
            "live",
            serde_json::json!({}),
        )),
    );
    told_local(
        book,
        &mut peer,
        cmd_wire::frame::Frame::SessionLeft(ended_state("done", "T")),
    );
    let rows = |sid: &str| -> Vec<JsonlLinePayload> {
        (0..10).map(|i| sized(&local(), sid, i, 100)).collect()
    };
    hold(&mut r.inner.lock(), r.book, &rows("live"));
    hold(&mut r.inner.lock(), r.book, &rows("done"));
    hold(&mut r.inner.lock(), r.book, &rows("new"));
    assert!(seqs_of(&r, "done").is_empty(), "已结束的那条该先丢");
    assert_eq!(seqs_of(&r, "live").len(), 10, "活的那条不该先丢");
    assert_eq!(seqs_of(&r, "new").len(), 10);
}

/// C2：同一个 sid 在两台机器上各是各的留存：一台修剪、从头重读都不碰另一台。
#[tokio::test]
async fn the_same_sid_on_two_machines_is_held_apart() {
    let replay = EventReplay::new();
    let local: Vec<_> = (0..5).map(|i| sized(&local(), "s", i, 10)).collect();
    let pi: Vec<_> = (0..REPLAY_TAIL_KEEP + TRIM_SLACK + 1)
        .map(|i| sized(&crate::origin::Origin::named("pi".to_string()), "s", i, 10))
        .collect();
    push_and_trim(&mut replay.inner.lock(), &local);
    push_and_trim(&mut replay.inner.lock(), &pi);
    let held = |origin: &str| {
        replay
            .inner
            .lock()
            .tails
            .get(&(origin.to_string(), "s".to_string()))
            .map(|t| t.lines.len())
    };
    assert_eq!(held("<local>"), Some(5), "那台的修剪碰了本机这条");
    assert_eq!(held("pi"), Some(REPLAY_TAIL_KEEP));
    replay
        .on_session_notice(crate::ui_contract::SessionFileNoticePayload {
            session_id: "s".into(),
            origin: crate::origin::Origin::named("pi"),
            change: crate::stream_source::FileChange::Truncated,
            said: String::new(),
        })
        .await;
    assert_eq!(held("pi"), None, "那台从头重读，旧的一代该丢");
    assert_eq!(held("<local>"), Some(5), "那台从头重读碰了本机这条");
}

/// R1：`forget` 连同那个会话的账一起抹掉（之后同名会话从头计数、没有最低留存）。
#[test]
fn forget_also_drops_the_session_accounting() {
    let replay = EventReplay::new();
    let batch: Vec<_> = (0..REPLAY_TAIL_KEEP * 2).map(|i| payload("s", i)).collect();
    push_and_trim(&mut replay.inner.lock(), &batch);
    assert_eq!(replay.stats().sessions, 1);
    replay.forget("s");
    assert_eq!(replay.stats().sessions, 0);
    assert!(seqs_of(&replay, "s").is_empty());
    push_and_trim(&mut replay.inner.lock(), &[payload("s", 0)]);
    assert_eq!(
        seqs_of(&replay, "s"),
        vec![0],
        "忘掉之后低 seq 的行照进（最低留存跟着忘了）"
    );
}

/// 两档那一套的名字：它们在任何一份生产代码里出现 = 分档（或那条登记命令）长回来了。
/// 运行时拼，免得本文件自己的散文命中自己（本文件不在扫描面里，但 `include_str` 之类将来可能把它拉进来）。
/// ⚠ 那张表的字段名（裸的 `tail_only`）**不进**针表：流模式旗标 `--tail-only` 在 `stream_source/` 里也叫这个名字，
/// 与重放缓冲无关（首跑现打：它是唯一一处命中）。那张表删掉之后编译器就管着它。
fn two_tier_needles() -> [String; 2] {
    [
        format!("keep_tail{}", "_only"),
        format!("replay_keep{}", "_tail_only"),
    ]
}

fn two_tier_hits(prod: &str) -> Vec<String> {
    two_tier_needles()
        .into_iter()
        .filter(|n| guard_core::contains_word(prod, n))
        .collect()
}

/// ★ R2：分档那一套（登记「只留尾巴」的方法、那张表、那条 Tauri 命令）在 monitor Rust 生产段与前端 TS 生产段**零命中**；
/// 正控：同一识别器在一段合成代码上两针全中、在「那条退役了」那种注释里不中（剥生产段真的在跑）。
#[test]
fn the_two_tier_registration_leaves_no_trace_in_production() {
    let synthetic = format!(
        "fn a() {{ replay.{}(\"s\"); }}\ninvoke(\"{}\")\n",
        two_tier_needles()[0],
        two_tier_needles()[1]
    );
    assert_eq!(
        two_tier_hits(&guard_core::production_code(&synthetic)).len(),
        2,
        "识别器空转"
    );
    assert!(
        two_tier_hits(&guard_core::production_code(&format!(
            "// 那条（`{}`）退役了\n",
            two_tier_needles()[1]
        )))
        .is_empty(),
        "注释里提到的名字被当成了生产代码 —— 剥生产段没在跑"
    );
    let root = guard_core::addr::repo_root();
    let generated = root.join("src").join("generated"); // ts-rs 生成物不是手写的生产代码
    let mut scanned = 0usize;
    let mut offenders = Vec::new();
    for (sub, ext) in [("src/frontend/shell/src", "rs"), ("src", "ts")] {
        for (p, text) in guard_core::scan_tree_excluding(&root.join(sub), &[ext], &[]) {
            let rel = p
                .strip_prefix(&root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            if p.starts_with(&generated) {
                continue;
            }
            scanned += 1;
            let hits = two_tier_hits(&guard_core::production_code(&text));
            if !hits.is_empty() {
                offenders.push(format!("{rel}：{hits:?}"));
            }
        }
    }
    assert!(scanned > 200, "只扫到 {scanned} 份 —— 扫描面坏了");
    assert!(
        offenders.is_empty(),
        "重放缓冲的「两档」又长回来了（每个订阅侧缓冲都要有上界，不许按「有没有登记」分档）：\n{}",
        offenders.join("\n")
    );
}

// ═══════════════════════════════════════════════════════════════════════
// 会话内容流的句柄（`subscribe` · credit · `Gap` · `Unseen`/`Seen` · 就绪点）
//
// 要求：「**回推优先 · 推不动才丢 · 丢必须说**」「`Gap` 必须在流里的原位」·
// `§3.3.5`「`call` 会失败、`subscribe` 不会」· `§8` 步 6「流那半收口成 `subscribe`」。
// 期望一律手写（位置、条数、格的种类），不从被测的计划函数派生。
// ═══════════════════════════════════════════════════════════════════════

use crate::chan::wire::{Body as WBody, By as WBy, HopFault as WHop, Item as WItem};

/// 记录器：`(webview, 订阅, 一次投递的格)`。
#[derive(Default)]
struct Rec(std::sync::Mutex<Vec<(String, u64, Vec<WItem>)>>);

impl ItemSink for Rec {
    fn deliver(&self, label: &str, sub: u64, items: Vec<WItem>) {
        self.0.lock().unwrap().push((label.to_string(), sub, items));
    }
}

impl Rec {
    fn all(&self) -> Vec<WItem> {
        self.0
            .lock()
            .unwrap()
            .iter()
            .flat_map(|(_, _, i)| i.clone())
            .collect()
    }
    fn clear(&self) {
        self.0.lock().unwrap().clear();
    }
}

/// 一格的体读回来：`("line", seq)` / `("start", 0)` / `("end", 0)`。
fn what(i: &WItem) -> (&'static str, u64, u64) {
    match i {
        WItem::Frame { seq, body } => {
            let v: serde_json::Value = serde_json::from_slice(&body.0).unwrap();
            if let Some(l) = v.get("line") {
                ("line", *seq, l["seq"].as_u64().unwrap())
            } else if let Some(b) = v.get("batch") {
                match b.as_str().unwrap() {
                    "start" => ("start", *seq, 0),
                    _ => ("end", *seq, 0),
                }
            } else {
                // 起停那几格：按键名认。
                let k = [
                    "added",
                    "status",
                    "left",
                    "listed",
                    "snapshot_inflight",
                    "watch",
                ]
                .into_iter()
                .find(|k| v.get(*k).is_some())
                .expect("认不出的一格");
                (k, *seq, 0)
            }
        }
        WItem::Gap { from_seq, to_seq } => ("gap", *from_seq, to_seq.unwrap_or(u64::MAX)),
        WItem::Unseen { .. } => ("unseen", 0, 0),
        WItem::Seen { .. } => ("seen", 0, 0),
        WItem::Closed { .. } => ("closed", 0, 0),
    }
}

fn hub() -> (Arc<EventReplay>, Arc<Rec>) {
    let (r, _) = hub_with_book();
    (r.0, r.1)
}

/// 带一本自己的成品缓存（不与并行的判据串味）。
fn hub_with_book() -> (
    (Arc<EventReplay>, Arc<Rec>),
    &'static parking_lot::RwLock<crate::session_book::Book>,
) {
    let book: &'static parking_lot::RwLock<crate::session_book::Book> =
        Box::leak(Box::new(parking_lot::RwLock::new(Default::default())));
    let mut r = EventReplay::new();
    r.book = book;
    let r = Arc::new(r);
    let rec = Arc::new(Rec::default());
    r.attach_sink(rec.clone());
    ((r, rec), book)
}

fn local() -> crate::origin::Origin {
    crate::origin::Origin::local()
}

fn lines(sid: &str, seqs: std::ops::Range<usize>) -> Vec<JsonlLinePayload> {
    seqs.map(|i| payload(sid, i)).collect()
}

/// ★ S1：实时那一份 —— 有 credit 当场交、没 credit 就丢（位置照占）；丢了之后**下一次交出去之前**原位给 `Gap`；
/// `want` 回来、手里有没说的丢失 ⇒ 当场给 `Gap`；`Gap` 与 `Unseen` 不占 credit。
#[tokio::test]
async fn live_frames_go_out_with_credit_and_drops_are_said_in_place() {
    let (r, rec) = hub();
    r.origin_seen(&local(), true);
    r.subscribe("w", 1, &local(), "session-lines", None, 2);
    r.ready_point(None).await; // 留存为空 ⇒ 只是过就绪点
    rec.clear();
    r.on_line_batch_awaited(lines("s", 0..3)).await; // credit 2 ⇒ 交 0、1，丢 2
    assert_eq!(
        rec.all().iter().map(what).collect::<Vec<_>>(),
        vec![("line", 0, 0), ("line", 1, 1)]
    );
    rec.clear();
    r.on_line_batch_awaited(lines("s", 3..4)).await; // credit 0 ⇒ 丢，位置 3
    assert!(rec.all().is_empty(), "没 credit 却交了");
    r.want("w", 1, 5); // 有 credit 了 ⇒ 当场说丢在哪：位置 [2, 4)
    assert_eq!(
        rec.all().iter().map(what).collect::<Vec<_>>(),
        vec![("gap", 2, 4)]
    );
    rec.clear();
    r.on_line_batch_awaited(lines("s", 4..5)).await;
    assert_eq!(
        rec.all().iter().map(what).collect::<Vec<_>>(),
        vec![("line", 4, 4)]
    );
    // credit：5 − 1（Gap 不占）＝ 4 ⇒ 再来 4 行都交、第 5 行丢
    rec.clear();
    r.on_line_batch_awaited(lines("s", 5..10)).await;
    assert_eq!(rec.all().len(), 4, "Gap 占了 credit");
}

/// ★ S1：一次攒出 ≥ 50 行 ⇒ 成批交：首块 `start` 开头、每块 `end` 收尾，末块先发（最新一段先到）。
#[tokio::test]
async fn a_bulk_increment_goes_out_as_a_batch_with_edges() {
    let (r, rec) = hub();
    r.origin_seen(&local(), true);
    r.subscribe("w", 1, &local(), "session-lines", None, 10_000);
    r.ready_point(None).await;
    rec.clear();
    r.on_line_batch_awaited(lines("s", 0..700)).await;
    let got: Vec<_> = rec.all().iter().map(what).collect();
    assert_eq!(got.len(), 700 + 3, "700 行 ＋ 首块 start ＋ 两块各一个 end");
    assert_eq!(got[0].0, "start");
    assert_eq!(
        got[1],
        ("line", 1, 100),
        "末块先发：第一块是最新的 600 行（100..700）"
    );
    assert_eq!(got[601].0, "end");
    assert_eq!(got[602], ("line", 602, 0));
    assert_eq!(got[702].0, "end");
    // 位置连续
    for (k, g) in got.iter().enumerate() {
        assert_eq!(g.1, k as u64, "第 {k} 格的位置");
    }
}

/// ★ S2：就绪点之前一格都不交（实时的行也不交，只进留存）；就绪点按 credit 交留存（不够就等 `want`，**不丢**），
/// 交完才返回；过了就绪点的 webview 再订整台机器 ⇒ 当场交。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_ready_point_replays_retained_lines_by_credit_and_waits_for_want() {
    let (r, rec) = hub();
    r.origin_seen(&local(), true);
    r.subscribe("main", 1, &local(), "session-lines", None, 3);
    r.on_line_batch_awaited(lines("s", 0..5)).await;
    assert!(rec.all().is_empty(), "就绪点之前交了格");
    let r2 = r.clone();
    let done = tokio::spawn(async move { r2.ready_point(None).await });
    // 等它交掉 credit 那 3 格、停下来等 want
    for _ in guard_core::wall::rounds() {
        if rec.all().len() >= 3 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(
        rec.all().iter().map(what).collect::<Vec<_>>(),
        vec![("start", 0, 0), ("line", 1, 0), ("line", 2, 1)]
    );
    assert!(
        !done.is_finished(),
        "credit 用完了还没等 —— 那就是丢了或越过了 credit"
    );
    r.want("main", 1, 100);
    done.await.unwrap();
    assert_eq!(
        rec.all().iter().map(what).collect::<Vec<_>>(),
        vec![
            ("start", 0, 0),
            ("line", 1, 0),
            ("line", 2, 1),
            ("line", 3, 2),
            ("line", 4, 3),
            ("line", 5, 4),
            // 有行、成品缓存里没说过 ⇒ 壳不补终局（去向由那台后端答，说不清也是它发的）。
            ("end", 6, 0),
        ]
    );
    // 过了就绪点：同一个 webview 再订一条（另一台机器的整台流）⇒ 当场交它的留存
    let mut remote = payload("rs", 0);
    remote.origin = crate::origin::Origin::named("box".to_string());
    r.on_line_batch_awaited(vec![remote]).await;
    rec.clear();
    let boxo = crate::origin::Origin::named("box".to_string());
    r.origin_seen(&boxo, true);
    r.subscribe("main", 2, &boxo, "session-lines", None, 10);
    for _ in guard_core::wall::rounds() {
        if rec.all().iter().any(|i| what(i).0 == "end") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(
        rec.all().iter().map(what).collect::<Vec<_>>(),
        vec![("start", 0, 0), ("line", 1, 0), ("end", 2, 0),]
    );
}

/// ★ S3：`session-lines/<sid>` 只交那一个会话（当场交留存、之后只交它的实时行）；别的机器的行一格都不交。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_session_scoped_subscription_only_gets_its_own_session() {
    let (r, rec) = hub();
    r.origin_seen(&local(), true);
    let mut far = payload("b", 9);
    far.origin = crate::origin::Origin::named("box".to_string()); // 同名会话、别的机器
    let mut early = lines("a", 0..2);
    early.extend(lines("b", 0..2));
    early.push(far.clone());
    r.on_line_batch_awaited(early).await;
    r.subscribe("viewer-b", 1, &local(), "session-lines/b", None, 100);
    for _ in guard_core::wall::rounds() {
        if rec.all().iter().any(|i| what(i).0 == "end") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    assert_eq!(
        rec.all().iter().map(what).collect::<Vec<_>>(),
        vec![
            ("start", 0, 0),
            ("line", 1, 0),
            ("line", 2, 1),
            ("end", 3, 0),
        ]
    );
    rec.clear();
    let mut mix = lines("a", 2..3);
    mix.extend(lines("b", 2..3));
    mix.push(far);
    r.on_line_batch_awaited(mix).await;
    assert_eq!(
        rec.all().iter().map(what).collect::<Vec<_>>(),
        vec![("line", 4, 2)] // 接着上面那格就绪点之后
    );
}

/// ★ S4：说不了的原位说（`subscribe` 不失败）：`from` 给了 ⇒ `Closed{Peer(bad_args)}`；认不出的 `kind` ⇒
/// `Closed{Peer(no_such_stream)}`；空白名 ⇒ `Closed{Ours(Misuse)}` —— 三者都不登记（之后的行一格都不交）。
/// 那台此刻看不见 ⇒ 第一格 `Unseen{1 open Unreachable}`；看得见 / 又看不见各原位说一次，状态没变不重复说。
#[tokio::test]
async fn what_cannot_be_served_is_said_in_place_and_unseen_is_not_the_end() {
    let (r, rec) = hub();
    r.subscribe(
        "w",
        1,
        &local(),
        "session-lines",
        Some(crate::chan::wire::Cursor(vec![1])),
        9,
    );
    r.subscribe("w", 2, &local(), "nope", None, 9);
    r.subscribe(
        "w",
        3,
        &crate::origin::Origin::named(" "),
        "session-lines",
        None,
        9,
    );
    let got = rec.0.lock().unwrap().clone();
    let peer_code = |i: &WItem| match i {
        WItem::Closed {
            by: WBy::Peer(WBody(b)),
        } => serde_json::from_slice::<serde_json::Value>(b).unwrap()["code"]
            .as_str()
            .unwrap()
            .to_string(),
        WItem::Closed { by: WBy::Ours(f) } => format!("ours:{f:?}"),
        other => panic!("不是 Closed：{other:?}"),
    };
    assert_eq!(
        got.iter()
            .map(|(_, id, i)| (*id, peer_code(&i[0])))
            .collect::<Vec<_>>(),
        vec![
            (1, "bad_args".to_string()),
            (2, "no_such_stream".to_string()),
            (3, "ours:Misuse".to_string())
        ]
    );
    // 那两格是我们自己的代码请求格式不对：那一句取表（「请求格式不对」），诊断（含流名）只进复制详情。
    let body_of = |i: &WItem| match i {
        WItem::Closed {
            by: WBy::Peer(WBody(b)),
        } => serde_json::from_slice::<serde_json::Value>(b).unwrap(),
        other => panic!("不是对端拒：{other:?}"),
    };
    for (_, id, i) in got.iter().filter(|(_, id, _)| *id < 3) {
        let v = body_of(&i[0]);
        assert_eq!(
            v["said"].as_str(),
            Some(copy_core::copy_text("beContract.malformed.say", &[]).as_str()),
            "第 {id} 格：{v}"
        );
    }
    let v = body_of(&got[1].2[0]);
    assert!(!v["said"].as_str().unwrap().contains("nope"), "{v}");
    assert!(v["detail"].as_str().unwrap().contains("nope"), "{v}");
    r.ready_point(None).await;
    rec.clear();
    r.on_line_batch_awaited(lines("s", 0..1)).await;
    assert!(rec.all().is_empty(), "没登记成的订阅收到了行");

    r.subscribe("w", 4, &local(), "session-lines", None, 9);
    assert!(matches!(
        rec.all()[..],
        [WItem::Unseen { at, why: WHop::Unreachable }] if at.idx == 1 && at.tag == "open"
    ));
    rec.clear();
    r.origin_seen(&local(), true);
    r.origin_seen(&local(), true); // 没变 ⇒ 不重复说
    r.origin_seen(&local(), false);
    let seen: Vec<_> = rec.all().iter().map(what).map(|w| w.0).collect();
    assert_eq!(seen, vec!["seen", "unseen"]);
    assert!(matches!(
        rec.all()[1],
        WItem::Unseen { at, why: WHop::Dropped } if at.tag == "read"
    ));
}

/// S4：撤了就一格都不交（在等 credit 的重放也随之停）；同一个 `(webview, 编号)` 再订一次 ⇒ 旧的那条作废。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stop_and_resubscribe_leave_no_orphans() {
    let (r, rec) = hub();
    r.origin_seen(&local(), true);
    r.on_line_batch_awaited(lines("s", 0..4)).await;
    r.subscribe("main", 1, &local(), "session-lines", None, 1);
    let r2 = r.clone();
    let done = tokio::spawn(async move { r2.ready_point(None).await });
    for _ in guard_core::wall::rounds() {
        if !rec.all().is_empty() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    r.stop("main", 1);
    done.await.unwrap(); // 等 credit 的重放随撤而停，不挂着
    rec.clear();
    r.want("main", 1, 10);
    r.on_line_batch_awaited(lines("s", 4..5)).await;
    assert!(rec.all().is_empty(), "撤了之后还在交");
    // 重订同一个编号：新的那条从位置 0 起，旧的那条不再收
    r.subscribe("main", 1, &local(), "session-lines", None, 10);
    for _ in guard_core::wall::rounds() {
        if rec.all().iter().any(|i| what(i).0 == "end") {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    let got: Vec<_> = rec.all().iter().map(what).collect();
    assert_eq!(got.first(), Some(&("start", 0, 0)), "新订阅不是从位置 0 起");
    assert_eq!(r.inner.lock().subs.len(), 1, "旧的那条还挂着");
}

/// ★**`changed/accounts` 那条流**（替掉裸事件 `remote-backend-ready`）只收三样：那台看不看得见（`Unseen` / `Seen`，
/// 与同台 `session-lines` **同一个来源** `origin_seen`）· 那台账号清单变了（恰好一格 `Frame`，体是约定那一串）· 丢过几格（`Gap`）。
///
/// 守的要求：「前端只有两个动作」· 看不见 ⇒ 第一格 `Unseen`，订阅照样成立 ·
/// `§3.3.4`（丢必须说，`Gap` 在原位）· `§15.3`（kind 由宿主注入的那一侧认）。
/// 两向隔离：会话行**不进** `changed/accounts`；账号那一格**不进** `session-lines`；别台的都不收。
/// 期望手写（位置、格的种类、体的原文），不从被测的计划函数派生。
#[tokio::test]
async fn the_changed_accounts_stream_carries_only_reachability_and_account_notices() {
    let (r, rec) = hub();
    let box_a = crate::origin::Origin::named("box-a");
    let box_b = crate::origin::Origin::named("box-b");
    let by_sub = |rec: &Rec| -> Vec<(u64, &'static str, u64)> {
        rec.0
            .lock()
            .unwrap()
            .iter()
            .flat_map(|(_, id, items)| {
                items.iter().map(move |i| match i {
                    WItem::Frame { seq, body } => {
                        let v: serde_json::Value = serde_json::from_slice(&body.0).unwrap();
                        let kind = if v.get("line").is_some() {
                            "line"
                        } else if v == serde_json::json!({}) {
                            "accounts"
                        } else {
                            "other-frame"
                        };
                        (*id, kind, *seq)
                    }
                    WItem::Gap { from_seq, to_seq } => (
                        *id,
                        "gap",
                        from_seq * 100 + to_seq.expect("这里只会有有界的 Gap"),
                    ),
                    WItem::Unseen { .. } => (*id, "unseen", 0),
                    WItem::Seen { .. } => (*id, "seen", 0),
                    WItem::Closed { .. } => (*id, "closed", 0),
                })
            })
            .collect()
    };

    // 看不见时订 ⇒ 每条第一格都是 `Unseen`（订阅照样成立）。
    r.subscribe("w", 1, &box_a, "changed/accounts", None, 1);
    r.subscribe("w", 2, &box_a, "session-lines", None, 10);
    r.subscribe("w", 3, &box_b, "changed/accounts", None, 5);
    assert_eq!(
        by_sub(&rec),
        vec![(1, "unseen", 0), (2, "unseen", 0), (3, "unseen", 0)]
    );
    rec.clear();

    // 连上 ⇒ 这台的两条订阅都收 `Seen`（同一个来源）；别台的不收。
    r.origin_seen(&box_a, true);
    assert_eq!(by_sub(&rec), vec![(1, "seen", 0), (2, "seen", 0)]);
    rec.clear();

    // 账号清单变了 ⇒ 只有这台的 `changed/accounts` 收一格、位置 0、体是约定那一串。
    r.changed(&box_a, "accounts", "{}".into());
    assert_eq!(by_sub(&rec), vec![(1, "accounts", 0)]);
    rec.clear();

    // 会话行 ⇒ 只进 `session-lines`（它过了就绪点之后）；`changed/accounts` 一格都不收，就绪点也不给它重放。
    r.ready_point(None).await;
    let mut remote_lines = lines("s", 0..2);
    for p in &mut remote_lines {
        p.origin = crate::origin::Origin::named("box-a".to_string());
    }
    r.on_line_batch_awaited(remote_lines).await;
    assert_eq!(by_sub(&rec), vec![(2, "line", 0), (2, "line", 1)]);
    rec.clear();

    // credit：第 1 条一开始只给了 1 格（已被上面那一格用掉）⇒ 再来一次就丢、位置照占；
    // `want` 回来 ⇒ 原位说 `Gap[1, 2)`；之后那一格从位置 2 起。
    r.changed(&box_a, "accounts", "{}".into());
    assert!(by_sub(&rec).is_empty(), "没 credit 却交了");
    r.want("w", 1, 3);
    assert_eq!(by_sub(&rec), vec![(1, "gap", 102)]);
    rec.clear();
    r.changed(&box_a, "accounts", "{}".into());
    assert_eq!(by_sub(&rec), vec![(1, "accounts", 2)]);
    rec.clear();

    // 断了 ⇒ `Unseen`（不是终点）。
    r.origin_seen(&box_a, false);
    assert_eq!(by_sub(&rec), vec![(1, "unseen", 0), (2, "unseen", 0)]);
}

// ═══════════════════════════════════════════════════════════════════════
// 会话流 `session-live-card`：同一张订阅表、同一套 credit 与 `Gap`（级 2），
// 不进留存（`history`）、不混进会话行那条流。设计住仓外。期望手写。
// ═══════════════════════════════════════════════════════════════════════

/// 本机后端那一侧的替身：要成品的那条连接发件箱之后那一块板（与生产同一个 `Board`，`src/backend/stream/tap.rs`），
/// 折出来的那一处交 [`EventReplay::on_live_now`]（本机那一台分派第一层交的那一下）。
#[derive(Default)]
struct LocalTap(face_core::live::Board);

impl LocalTap {
    fn send(&mut self, r: &EventReplay, o: &crate::origin::Origin, card: cmd_wire::live::LiveCard) {
        if let Some(live) = self.0.step(&card) {
            r.on_live_now(o, live);
        }
    }
}

/// 那张卡的第 `n` 帧：0 ＝ 整卡（一块空正文），之后每帧那一块的一段里多一个 `x`（尾巴就是那一段，折好的正文长度就是 `n`）。
fn tap(n: u64) -> cmd_wire::live::LiveCard {
    let v = if n == 0 {
        serde_json::json!({"sid":"sid-t","card":0,"n":0,"op":"open","rid":"m","phase":"streaming","clipped":false,
            "blocks":[{"kind":"text","md":[]}]})
    } else {
        let x = "x".repeat(n as usize);
        serde_json::json!({"sid":"sid-t","card":0,"n":n,"op":"text","i":0,"keep":0,"tail":[{"t":"p","k":[x]}]})
    };
    serde_json::from_value(v).unwrap()
}

/// 交出去的一格是活卡（壳折好的整份或尾巴）：读出它是哪一种、折到了第几帧（正文长度）。
fn tap_what(i: &WItem) -> (&'static str, u64, u64) {
    match i {
        WItem::Frame { seq, body } => {
            let v: serde_json::Value = serde_json::from_slice(&body.0).unwrap();
            match v.get("live") {
                Some(l) => {
                    let (kind, first) = match l["t"].as_str() {
                        Some("tail") => ("tail", &l["tail"]["blocks"][0]),
                        _ => ("tap", &l["whole"]["cards"][0]["body"][0]),
                    };
                    let text = first["k"][0].as_str().unwrap_or("");
                    (kind, *seq, text.chars().count() as u64)
                }
                None => what(i),
            }
        }
        other => what(other),
    }
}

/// 本机的活卡成品（本机后端那条连接发件箱之后那块板折好的，`live_now`）原样交：开卡交整份、一段字只交那张卡的尾巴。
#[tokio::test]
async fn local_live_cards_go_out_as_the_backend_folded_them_whole_then_tail() {
    let (r, rec) = hub();
    let mut lt = LocalTap::default();
    r.origin_seen(&local(), true);
    r.subscribe("w", 7, &local(), "session-live-card", None, 100);
    rec.clear();
    for n in 0..3 {
        lt.send(&r, &local(), tap(n));
    }
    let got = rec.all();
    let WItem::Frame { body, .. } = &got[0] else {
        panic!("{got:?}")
    };
    let v: serde_json::Value = serde_json::from_slice(&body.0).unwrap();
    assert_eq!(
        v,
        serde_json::json!({"origin":"<local>","live":{"t":"whole","whole":{"sid":"sid-t","cards":[
            {"card":0,"rid":"m","phase":"streaming","clipped":false,
             "head":copy_core::copy_text("liveCard.state.streaming", &[]),"body":[],
             "last":copy_core::copy_text("runs.last.say", &[])}]}}})
    );
    let WItem::Frame { body, .. } = got.last().unwrap() else {
        panic!("{got:?}")
    };
    let v: serde_json::Value = serde_json::from_slice(&body.0).unwrap();
    assert_eq!(
        v,
        serde_json::json!({"origin":"<local>","live":{"t":"tail","tail":{"sid":"sid-t","card":0,"keep":0,
            "blocks":[{"t":"p","k":["xx"]}],"last":copy_core::copy_text("runs.last.say", &[])}}})
    );
}

/// 本机后端替别台折好的一格（[`cmd_wire::frame::LiveNow`]，手写）：0 ＝ 开卡（整份、正文空）；之后那一段 `n` 个 `x`（变的是尾巴，整份带上那一段）。
fn folded(n: u64) -> cmd_wire::frame::LiveNow {
    folded_at("sid-t", n)
}

/// 同 [`folded`]，那一处是会话 `sid` 的主运行。
fn folded_at(sid: &str, n: u64) -> cmd_wire::frame::LiveNow {
    let body = if n == 0 {
        serde_json::json!([])
    } else {
        serde_json::json!([{"t":"p","k":["x".repeat(n as usize)]}])
    };
    let whole = serde_json::json!({"sid":sid,"cards":[{"card":0,"rid":"m","phase":"streaming","clipped":false,
        "head":"头一行","body":body,"last":"最近一句"}]});
    let change = if n == 0 {
        serde_json::json!({"t":"whole","whole":whole})
    } else {
        serde_json::json!({"t":"tail","tail":{"sid":sid,"card":0,"keep":0,"blocks":body,"last":"最近一句"}})
    };
    serde_json::from_value(serde_json::json!({"change": change, "whole": whole})).unwrap()
}

/// ★ 先红的那一条：别台的活卡是本机后端折好的成品 ⇒ 壳原样交订了那台的订阅（尾巴就是尾巴）；丢过一格 ⇒ 那一处下一格交它带来的整份；
/// 别台的不交给订了本机的。
#[tokio::test]
async fn a_machines_folded_live_cards_go_out_as_is_and_a_dropped_spot_gets_the_whole() {
    let (r, rec) = hub();
    let pi = crate::origin::Origin::named("pi");
    r.origin_seen(&pi, true);
    r.subscribe("w", 7, &pi, "session-live-card", None, 2);
    r.subscribe("w", 8, &local(), "session-live-card", None, 100);
    rec.clear();
    let first = folded(0);
    r.on_live_now(&pi, first.clone());
    for n in 1..3 {
        r.on_live_now(&pi, folded(n));
    }
    let got = rec.0.lock().unwrap().clone();
    assert!(
        got.iter().all(|(_, sub, _)| *sub == 7),
        "别台的交给了订本机的：{got:?}"
    );
    let WItem::Frame { body, .. } = &got[0].2[0] else {
        panic!("{got:?}")
    };
    let v: serde_json::Value = serde_json::from_slice(&body.0).unwrap();
    assert_eq!(
        v,
        serde_json::json!({"origin": "pi", "live": serde_json::to_value(&first.change).unwrap()}),
        "原样交那一格"
    );
    assert_eq!(
        rec.all().iter().map(tap_what).collect::<Vec<_>>(),
        vec![("tap", 0, 0), ("tail", 1, 1)]
    );
    rec.clear();
    r.want("w", 7, 4);
    r.on_live_now(&pi, folded(3));
    r.on_live_now(&pi, folded(4));
    assert_eq!(
        rec.all().iter().map(tap_what).collect::<Vec<_>>(),
        vec![("gap", 2, 3), ("tap", 3, 3), ("tail", 4, 4)],
        "丢过一格 ⇒ 那一处下一格交带来的整份，之后照旧交尾巴"
    );
}

/// 那台流上丢过一格（本机后端转来的 `gap`，说不准丢的是不是一格活卡、是哪一处）⇒ 每一处下一格先交带来的整份，之后照旧交尾巴。
#[tokio::test]
async fn a_gap_on_a_machines_stream_makes_each_spot_go_out_whole_once() {
    let (r, rec) = hub();
    let pi = crate::origin::Origin::named("pi");
    r.origin_seen(&pi, true);
    r.subscribe("w", 7, &pi, "session-live-card", None, 100);
    rec.clear();
    r.on_live_now(&pi, folded_at("sid-t", 0));
    r.on_live_now(&pi, folded_at("sid-u", 0));
    r.on_live_now(&pi, folded_at("sid-t", 1));
    r.live_gap(&pi);
    // 两处各先交一次整份（开卡那一格本身就是整份，不再多交），之后照旧交尾巴。
    r.on_live_now(&pi, folded_at("sid-u", 2));
    r.on_live_now(&pi, folded_at("sid-t", 3));
    r.on_live_now(&pi, folded_at("sid-t", 4));
    r.on_live_now(&pi, folded_at("sid-u", 5));
    r.on_live_now(&pi, folded_at("sid-v", 0));
    r.on_live_now(&pi, folded_at("sid-v", 1));
    assert_eq!(
        rec.all().iter().map(tap_what).collect::<Vec<_>>(),
        vec![
            ("tap", 0, 0),
            ("tap", 1, 0),
            ("tail", 2, 1),
            ("tap", 3, 2),
            ("tap", 4, 3),
            ("tail", 5, 4),
            ("tail", 6, 5),
            ("tap", 7, 0),
            ("tail", 8, 1),
        ],
        "丢过一格之后每一处先交整份、只交一次"
    );
}

/// T5b：订了 `session-live-card` ⇒ 当场就是实时的（没有就绪点、没有重放）；有 credit 交、没 credit 丢且位置照占、`want` 回来原位 `Gap`；
/// 别的机器的 tap 不交；tap **不进留存**（`stats().history_len` 不变）。
#[tokio::test]
async fn tap_frames_ride_the_same_subscription_table_with_credit_and_in_place_gaps() {
    let (r, rec) = hub();
    let mut lt = LocalTap::default();
    r.origin_seen(&local(), true);
    r.subscribe("w", 7, &local(), "session-live-card", None, 2);
    rec.clear();
    for n in 0..3 {
        lt.send(&r, &local(), tap(n));
    }
    LocalTap::default().send(&r, &crate::origin::Origin::named("pi"), tap(9)); // 别的机器
    assert_eq!(
        rec.all().iter().map(tap_what).collect::<Vec<_>>(),
        vec![("tap", 0, 0), ("tail", 1, 1)]
    );
    rec.clear();
    r.want("w", 7, 4);
    assert_eq!(
        rec.all().iter().map(tap_what).collect::<Vec<_>>(),
        vec![("gap", 2, 3)]
    );
    rec.clear();
    lt.send(&r, &local(), tap(3));
    lt.send(&r, &local(), tap(4));
    assert_eq!(
        rec.all().iter().map(tap_what).collect::<Vec<_>>(),
        vec![("tap", 3, 3), ("tail", 4, 4)],
        "丢过一格 ⇒ 那一处下一格交整份（不在缺了一格的底子上接尾巴），之后照旧交尾巴"
    );
    assert_eq!(r.stats().history_len, 0, "tap 进了重放留存");
}

/// 一轮长回答（500 段 × 40 字，每 10 段一个自然段 ⇒ 2 万字、50 段）一段一帧：壳交给界面的字节随尾巴走、不随整张卡走 ——
/// 每格只带正在写的那一段（≤ 1 200 字节上下），整轮不过 1 MB（每格交整张卡时是 28 MB 级）。顺带印出总数（`--nocapture`）。
/// 帧照后端那一形写（开卡一帧整卡，之后每帧 `keep` ＝ 已写完的自然段数、尾巴是正在写的那一段）。
#[tokio::test]
async fn live_card_bytes_to_the_page_follow_the_tail_not_the_whole_card() {
    let (r, rec) = hub();
    let mut lt = LocalTap::default();
    r.origin_seen(&local(), true);
    r.subscribe("w", 7, &local(), "session-live-card", None, 100_000);
    rec.clear();
    lt.send(&r, &local(), tap(0));
    let piece = "游标分页调用点要跟着改测试也补一条红的".repeat(2);
    let piece: String = piece.chars().take(40).collect();
    let mut para = String::new();
    for k in 0..500u64 {
        if k % 10 == 0 {
            para.clear();
        }
        para.push_str(&piece);
        let v = serde_json::json!({"sid":"sid-t","card":0,"n":k + 1,"op":"text","i":0,"keep":k / 10,
            "tail":[{"t":"p","k":[para.clone()]}]});
        lt.send(&r, &local(), serde_json::from_value(v).unwrap());
    }
    let (mut frames, mut bytes) = (0usize, 0usize);
    for i in rec.all() {
        if let WItem::Frame { body, .. } = i {
            frames += 1;
            bytes += body.0.len();
        }
    }
    println!("READING live-card to page: frames={frames} bytes={bytes}");
    assert_eq!(frames, 501, "每段一格");
    assert!(bytes < 1_000_000, "壳交给界面 {bytes} 字节：在交整张卡");
}

/// T5c：两条流互不串：会话行不交给 tap 订阅、tap 不交给会话行订阅（两向）。
#[tokio::test]
async fn tap_and_lines_never_cross_into_each_others_subscriptions() {
    let (r, rec) = hub();
    let mut lt = LocalTap::default();
    r.origin_seen(&local(), true);
    r.subscribe("w", 1, &local(), "session-lines", None, 100);
    r.subscribe("w", 2, &local(), "session-live-card", None, 100);
    r.ready_point(None).await;
    rec.clear();
    r.on_line_batch_awaited(lines("s", 0..2)).await;
    lt.send(&r, &local(), tap(0));
    let got = rec.0.lock().unwrap().clone();
    let to = |sub: u64| -> Vec<(&'static str, u64, u64)> {
        got.iter()
            .filter(|(_, s, _)| *s == sub)
            .flat_map(|(_, _, i)| i.iter().map(tap_what).collect::<Vec<_>>())
            .collect()
    };
    assert_eq!(to(1), vec![("line", 0, 0), ("line", 1, 1)]);
    assert_eq!(to(2), vec![("tap", 0, 0)]);
}

/// 记录文件的出声交给**订了那台 / 那一个会话**的实时订阅，占 credit、原位 `Gap` 与行同一套；
/// 别的机器 / 别的会话的订阅收不到；不进留存（就绪点之后才订的那条，拿不到之前那一句）。
#[tokio::test]
async fn a_session_file_notice_goes_to_the_subscribers_of_that_session_only() {
    let (r, rec) = hub();
    r.origin_seen(&local(), true);
    r.subscribe("w", 1, &local(), "session-lines", None, 10);
    r.subscribe("w", 2, &local(), "session-lines/other", None, 10);
    r.subscribe(
        "w",
        3,
        &crate::origin::Origin::named("far"),
        "session-lines",
        None,
        10,
    );
    r.ready_point(None).await;
    rec.clear();
    r.on_session_notice(crate::ui_contract::SessionFileNoticePayload {
        session_id: "s".into(),
        origin: crate::origin::Origin::local(),
        change: crate::stream_source::FileChange::Gone,
        said: "甲句".into(),
    })
    .await;
    let got = rec.all();
    assert_eq!(got.len(), 1, "不是恰好交给订了本机整台的那一条：{got:?}");
    match &got[0] {
        WItem::Frame { body, .. } => {
            let v: serde_json::Value = serde_json::from_slice(&body.0).unwrap();
            assert_eq!(v["file_notice"]["session_id"], "s");
            assert_eq!(v["file_notice"]["change"], "gone");
            assert_eq!(v["file_notice"]["said"], "甲句", "那一句原样交前端");
            let mut keys: Vec<&str> = v["file_notice"]
                .as_object()
                .unwrap()
                .keys()
                .map(String::as_str)
                .collect();
            keys.sort_unstable();
            assert_eq!(
                keys,
                ["change", "origin", "said", "session_id"],
                "格里只带界面与分流读的那几样"
            );
        }
        other => panic!("{other:?}"),
    }
}

/// 「已从头重读」（截短 / 改写）⇒ 后端行号从 0 重数 ⇒ 留存里这个会话旧的一代
/// 同一拍丢（别的会话不动）；「不见了」不丢（没重读、号没换代）。
#[tokio::test]
async fn a_reread_notice_drops_the_old_generation_of_that_session_only() {
    for (change, s_left) in [
        (crate::stream_source::FileChange::Truncated, vec![]),
        (crate::stream_source::FileChange::Rewritten, vec![]),
        (crate::stream_source::FileChange::Gone, vec![0u64, 1, 2]),
    ] {
        let replay = EventReplay::new();
        push_and_trim(&mut replay.inner.lock(), &lines("s", 0..3));
        push_and_trim(&mut replay.inner.lock(), &lines("t", 0..2));
        replay
            .on_session_notice(crate::ui_contract::SessionFileNoticePayload {
                session_id: "s".into(),
                origin: crate::origin::Origin::local(),
                change,
                said: String::new(),
            })
            .await;
        assert_eq!(seqs_of(&replay, "s"), s_left, "{}", change.as_wire());
        assert_eq!(
            seqs_of(&replay, "t"),
            vec![0, 1],
            "{}：别的会话被连带丢了",
            change.as_wire()
        );
    }
}

/// 逐字「超长行在流里**原位**给 `Gap`，加『知道丢了、不知道丢到哪』一形（`to_seq` 缺省）」：
/// 丢在第 2、3 行之间 ⇒ 这台的订阅在那两格之间恰好收一格 `Gap{from=2, to 缺}`，不占位置（下一行仍是位置 2）、不占 credit；
/// 别的机器的订阅一格不收。
#[tokio::test]
async fn a_line_lost_somewhere_is_said_in_place_as_an_open_gap() {
    let (r, rec) = hub();
    let far = crate::origin::Origin::named("far".to_string());
    r.origin_seen(&local(), true);
    r.origin_seen(&far, true);
    r.subscribe("w", 1, &local(), "session-lines", None, 3);
    r.subscribe("w", 2, &far, "session-lines", None, 3);
    r.ready_point(None).await;
    rec.clear();
    r.on_line_batch_awaited(lines("s", 0..2)).await;
    r.on_lost_somewhere(crate::origin::LOCAL);
    r.on_line_batch_awaited(lines("s", 2..3)).await;
    assert_eq!(
        rec.all().iter().map(what).collect::<Vec<_>>(),
        vec![
            ("line", 0, 0),
            ("line", 1, 1),
            ("gap", 2, u64::MAX),
            ("line", 2, 2)
        ]
    );
    let subs: Vec<u64> = rec.0.lock().unwrap().iter().map(|(_, id, _)| *id).collect();
    assert!(
        subs.iter().all(|id| *id == 1),
        "别的机器的订阅收到了：{subs:?}"
    );
}

/// 那台答的去向（`text` 是那台写的短名）。
fn ended_state(sid: &str, text: &str) -> cmd_wire::frame::SessionLeft {
    crate::frame_fixtures::session_left(sid, "ended", text)
}

fn ended(sid: &str) -> crate::ui_contract::SessionStreamFrame {
    crate::session_book::Out::Left {
        origin: "<local>".into(),
        left: ended_state(sid, "T"),
    }
    .frame()
}

/// ★ 就绪点把起停按成品缓存原位重放 —— 骨架在留存行之前、终局在之后；手里有没说的丢失时，起停那一格之前原位先给 `Gap`。
#[tokio::test]
async fn the_ready_point_puts_lifecycle_frames_around_the_lines() {
    let mut peer = face_core::book::SessionBook::default();
    let ((r, rec), book) = hub_with_book();
    r.origin_seen(&local(), true);
    told_local(
        book,
        &mut peer,
        cmd_wire::frame::Frame::SessionAdded(crate::frame_fixtures::session_added(
            "a",
            serde_json::json!({}),
        )),
    );
    told_local(
        book,
        &mut peer,
        cmd_wire::frame::Frame::SessionLeft(ended_state("b", "T")),
    );
    r.on_line_batch_awaited(lines("b", 0..2)).await; // 就绪点之前：只进留存
    r.subscribe("w", 1, &local(), "session-lines", None, 10);
    r.ready_point(None).await;
    assert_eq!(
        rec.all().iter().map(|i| what(i).0).collect::<Vec<_>>(),
        vec!["added", "start", "line", "line", "end", "left"],
        "就绪点：骨架（一条活会话一格）→ 留存行 → 终局"
    );
    rec.clear();
    r.on_line_batch_awaited(lines("c", 0..10)).await; // 10 − 6 格 ⇒ 交 4 行、丢 6 行
    rec.clear();
    r.on_lifecycle("<local>", vec![ended("c")]);
    assert_eq!(
        rec.all().iter().map(|i| what(i).0).collect::<Vec<_>>(),
        vec!["gap", "left"],
        "没 credit 也照交起停（先原位说丢在哪）"
    );
}

/// 手上留着的 ＝ 留存里那台有行的会话：多一条 · 少一条都叫醒名单那一侧重报；同一条多进几行不叫。
#[tokio::test]
async fn what_is_kept_follows_the_retention_and_wakes_the_list() {
    let (r, _rec) = hub();
    let mut ticks = r.watch_changes();
    ticks.borrow_and_update();
    r.on_line_batch_awaited(lines("x", 0..2)).await;
    assert!(ticks.has_changed().unwrap(), "多了一条没叫");
    ticks.borrow_and_update();
    assert_eq!(r.kept(&local()), BTreeSet::from(["x".to_string()]));
    r.on_line_batch_awaited(lines("x", 2..3)).await;
    assert!(!ticks.has_changed().unwrap(), "同一条多几行不该叫");
    r.forget("x");
    assert!(ticks.has_changed().unwrap(), "少了一条没叫");
    assert!(r.kept(&local()).is_empty());
}

/// 手上留着的也含主窗口的 tab（固定复活的那几条没行）：报上来的多一条 · 少一条叫醒名单那一侧，同一份再报不叫。
#[tokio::test]
async fn the_main_window_tabs_are_kept_too() {
    let (r, _rec) = hub();
    let mut ticks = r.watch_changes();
    ticks.borrow_and_update();
    r.set_main_kept([("<local>".to_string(), "p".to_string())]);
    assert!(ticks.has_changed().unwrap(), "多了一条没叫");
    ticks.borrow_and_update();
    assert_eq!(r.kept(&local()), BTreeSet::from(["p".to_string()]));
    r.set_main_kept([("<local>".to_string(), "p".to_string())]);
    assert!(!ticks.has_changed().unwrap(), "同一份再报不该叫");
    r.set_main_kept([]);
    assert!(ticks.has_changed().unwrap(), "少了一条没叫");
    assert!(r.kept(&local()).is_empty());
}

/// 主窗口手上一个没行的 tab、那台答过它已结束 ⇒ F5 重放里照样有那一格（不只留存有行的那几条）。
#[tokio::test]
async fn a_tab_without_lines_gets_its_answered_end_replayed() {
    let mut peer = face_core::book::SessionBook::default();
    let ((r, rec), book) = hub_with_book();
    r.origin_seen(&local(), true);
    told_local(
        book,
        &mut peer,
        cmd_wire::frame::Frame::SessionsReplayed(cmd_wire::frame::SessionsReplayed {}),
    );
    told_local(
        book,
        &mut peer,
        cmd_wire::frame::Frame::SessionLeft(ended_state("p", "那台写的")),
    );
    r.set_main_kept([("<local>".to_string(), "p".to_string())]);
    r.subscribe("w", 1, &local(), "session-lines", None, 100);
    r.ready_point(None).await;
    let ended: Vec<String> = rec
        .all()
        .iter()
        .filter_map(|i| match i {
            WItem::Frame { body, .. } => {
                let v: serde_json::Value = serde_json::from_slice(&body.0).unwrap();
                v.get("left").map(|e| e["sid"].to_string())
            }
            _ => None,
        })
        .collect();
    assert_eq!(ended, vec!["\"p\"".to_string()]);
}

/// ★ 「已结束」只由那台答：那台报完了清单、留存有 x、账里没有 x ⇒ 重放不替它说；那台答了 x 已结束 ⇒
/// 交界面的 `ended` 那一格只有一格，字是那台写的那句。
#[tokio::test]
async fn an_ended_cell_carries_the_words_of_the_backend_that_answered_it() {
    use crate::session_book::In;
    let mut peer = face_core::book::SessionBook::default();
    let ((r, rec), book) = hub_with_book();
    r.origin_seen(&local(), true);
    told_local(
        book,
        &mut peer,
        cmd_wire::frame::Frame::SessionsReplayed(cmd_wire::frame::SessionsReplayed {}),
    );
    r.on_line_batch_awaited(lines("x", 0..1)).await;
    r.subscribe("w", 1, &local(), "session-lines", None, 100);
    r.ready_point(None).await;
    let out = book.write().step(In::Told {
        origin: "<local>".into(),
        frame: cmd_wire::frame::Frame::SessionLeft(ended_state("x", "那台写的")),
    });
    r.on_lifecycle("<local>", out.iter().map(|o| o.frame()).collect());
    let ended: Vec<serde_json::Value> = rec
        .all()
        .iter()
        .filter_map(|i| match i {
            WItem::Frame { body, .. } => {
                let v: serde_json::Value = serde_json::from_slice(&body.0).unwrap();
                v.get("left").cloned()
            }
            _ => None,
        })
        .collect();
    assert_eq!(ended.len(), 1, "只该有那台答的那一格：{ended:?}");
    assert_eq!(ended[0]["sid"], "x");
    assert_eq!(ended[0]["face"]["life"]["is"], "ended");
    assert_eq!(ended[0]["face"]["name"], "那台写的");
}

/// ★ 起停那几格没 credit 也照交、照扣（credit 可欠）：欠着的时候行照丢、原位 `Gap`；还清之后下一行照交。
#[tokio::test]
async fn lifecycle_frames_go_out_without_credit_and_are_owed() {
    let (r, rec) = hub();
    r.origin_seen(&local(), true);
    r.subscribe("w", 1, &local(), "session-lines", None, 0);
    r.ready_point(None).await;
    rec.clear();
    r.on_lifecycle("<local>", vec![ended("c")]); // credit 0 ⇒ 照交，欠一格
    assert_eq!(
        rec.all().iter().map(|i| what(i).0).collect::<Vec<_>>(),
        vec!["left"]
    );
    rec.clear();
    r.on_line_batch_awaited(lines("c", 0..1)).await; // 欠着 ⇒ 丢，位置 1
    assert!(rec.all().is_empty(), "欠着 credit 却交了行");
    r.want("w", 1, 1); // 还上欠的那一格：仍是 0
    assert!(rec.all().is_empty(), "credit 还没回正就说了丢失");
    r.want("w", 1, 1);
    assert_eq!(
        rec.all().iter().map(what).collect::<Vec<_>>(),
        vec![("gap", 1, 2)]
    );
    rec.clear();
    r.on_line_batch_awaited(lines("c", 1..2)).await;
    assert_eq!(
        rec.all().iter().map(what).collect::<Vec<_>>(),
        vec![("line", 2, 1)]
    );
}

/// 只跟一个会话的订阅（`session-lines/<sid>`）只收说它那一条的格：它所在的那台看不见了也是逐条的一格 `left`（说不清），
/// 不收「清单报完了」这种整台的簿记；说别的会话的格照旧不收。
#[test]
fn a_single_session_subscription_hears_only_its_own_session() {
    use crate::ui_contract::{self as b, SessionStreamFrame as F};
    let unclear = F::Left(crate::frame_fixtures::session_left("mine", "unclear", "T"));
    let listed = F::Listed(b::OriginSessionsListedPayload {
        origin: crate::origin::Origin::local(),
    });
    let other = ended("other");
    assert!(unclear.reaches(Some("mine")) && unclear.reaches(None));
    assert!(!listed.reaches(Some("mine")) && listed.reaches(None));
    assert!(!other.reaches(Some("mine")) && other.reaches(Some("other")));
}

/// 〔要求住址 「`session.tasks` 推送改 `chan.subscribe(origin, …)`」〕`changed/<主题>` 流：这台某样东西变了 ⇒ 只有订了这台这个主题的收一格、
/// 体恰是交进来的那一份格体（壳不解释）；别台的 · 同台别的主题的都不收。主题不在壳里认：新主题照收。期望手写。
#[tokio::test]
async fn a_changed_cell_reaches_only_its_own_machine_and_topic() {
    let (r, rec) = hub();
    let box_a = crate::origin::Origin::named("box-a");
    let box_b = crate::origin::Origin::named("box-b");
    r.subscribe("w", 1, &box_a, "changed/tasks", None, 4);
    r.subscribe("w", 2, &box_a, "changed/accounts", None, 4);
    r.subscribe("w", 3, &box_b, "changed/tasks", None, 4);
    r.subscribe("w", 4, &box_a, "changed/plan", None, 4);
    r.subscribe("w", 5, &box_a, "changed/some_new_topic", None, 4);
    rec.clear();
    r.changed(&box_a, "tasks", r#"{"key":"s1"}"#.into());
    r.changed(
        &box_a,
        "plan",
        r#"{"key":"/work/ledger","rev":"r1","body":{"needs":3}}"#.into(),
    );
    r.changed(&box_a, "some_new_topic", "{}".into());
    let got: Vec<(u64, serde_json::Value)> = rec
        .0
        .lock()
        .unwrap()
        .iter()
        .flat_map(|(_, id, items)| {
            items.iter().filter_map(move |i| match i {
                WItem::Frame { body, .. } => Some((*id, serde_json::from_slice(&body.0).unwrap())),
                _ => None,
            })
        })
        .collect();
    assert_eq!(
        got,
        vec![
            (1, serde_json::json!({"key": "s1"})),
            (
                4,
                serde_json::json!({"key": "/work/ledger", "rev": "r1", "body": {"needs": 3}})
            ),
            (5, serde_json::json!({})),
        ]
    );
}

/// 流名 `changed/<主题>`：主题空 / 带 `/` / 没有主题 ⇒ 没有这条流（`Closed` 原位说不行）。
#[test]
fn a_changed_stream_needs_one_topic() {
    for bad in ["changed", "changed/", "changed/a/b"] {
        assert_eq!(parse_kind(bad), Err(()), "{bad}");
    }
    assert_eq!(
        parse_kind("changed/quota"),
        Ok(Stream::Changed("quota".into()))
    );
}

/// 终端实时预览 `terminal-screen/<票>` 流：那台推来一格 ⇒ 只有订了**那台的那张票**的收、体原样（monitor 不解释）；
/// 别的票 · 别台同票都不收；空票订不上（`no_such_stream`）。本机远端同一个口。期望手写。
#[tokio::test]
async fn the_terminal_screen_stream_carries_the_cell_to_that_origins_ticket_only() {
    let (r, rec) = hub();
    let local = crate::origin::Origin::local();
    let box_a = crate::origin::Origin::named("box-a");
    r.subscribe("w", 1, &box_a, "terminal-screen/t-1", None, 4);
    r.subscribe("w", 2, &box_a, "terminal-screen/t-2", None, 4);
    r.subscribe("w", 3, &local, "terminal-screen/t-1", None, 4);
    rec.clear();
    r.subscribe("w", 4, &box_a, "terminal-screen/", None, 4);
    let refused =
        rec.0.lock().unwrap().iter().any(|(_, id, items)| {
            *id == 4 && items.iter().any(|i| matches!(i, WItem::Closed { .. }))
        });
    assert!(refused, "空票那一形该当场说没有这条流");
    rec.clear();
    r.on_terminal_screen(&box_a, "t-1", r#"{"seq":1,"view":{}}"#.to_string());
    r.on_terminal_screen(&local, "t-1", r#"{"why":"gone","said":"x"}"#.to_string());
    let got: Vec<(u64, serde_json::Value)> = rec
        .0
        .lock()
        .unwrap()
        .iter()
        .flat_map(|(_, id, items)| {
            items.iter().filter_map(move |i| match i {
                WItem::Frame { body, .. } => Some((*id, serde_json::from_slice(&body.0).unwrap())),
                _ => None,
            })
        })
        .collect();
    assert_eq!(
        got,
        vec![
            (1, serde_json::json!({"seq": 1, "view": {}})),
            (3, serde_json::json!({"why": "gone", "said": "x"}))
        ]
    );
}

/// 本机后端那条连接换成一根内存双工管子（登记在 `<local>` 名下，认 `commands`；调用方先拿 `local_origin_test_lock`），
/// 对端由用例扮演：读壳写出去的请求行。
fn local_peer(commands: &[&str]) -> tokio::io::BufReader<tokio::io::DuplexStream> {
    let (mine, theirs) = tokio::io::duplex(64 * 1024);
    let hello = crate::inbound_client::witness_of(&crate::frame_fixtures::our_hello(commands))
        .expect("是 Hello 帧");
    crate::inbound_client::register(crate::inbound_client::park(mine).into_client(hello));
    tokio::io::BufReader::new(theirs)
}

/// 对端在 `within` 里收到的 `terminal-unfollow` 请求，一条一个 `(cmd, ticket, machine)`（`machine` 空 ＝ 问本机自己），排好序。
/// 本机连接一个进程只有一条：同时在跑的别的判据经它问的别的命令（没通道那一问之类）也落到这根管子上，不数。
async fn requests_within(
    peer: &mut tokio::io::BufReader<tokio::io::DuplexStream>,
    within: std::time::Duration,
) -> Vec<(String, String, String)> {
    use tokio::io::AsyncBufReadExt as _;
    let mut out = Vec::new();
    loop {
        let mut line = String::new();
        match tokio::time::timeout(within, peer.read_line(&mut line)).await {
            Ok(Ok(n)) if n > 0 => {
                let v: serde_json::Value = serde_json::from_str(line.trim_end()).unwrap();
                let s = |x: &serde_json::Value| x.as_str().unwrap_or_default().to_string();
                if v["cmd"] == "terminal-unfollow" {
                    out.push((s(&v["cmd"]), s(&v["args"]["ticket"]), s(&v["machine"])));
                }
            }
            _ => break,
        }
    }
    out.sort();
    out
}

/// 终端画面流撤掉 ⇒ 句柄替界面向那台发一次 `terminal-unfollow {ticket}`（本机问本机自己；别台经本机那条连接、信封带 `machine`）——
/// 界面 `stop` · 同一编号被重订 · 页面重载 / 窗口没了整窗清掉都算；别的流撤掉不退订；只退一次。期望手写。
#[tokio::test]
async fn dropping_a_terminal_screen_subscription_unfollows_that_ticket_on_that_origin() {
    let _g = crate::inbound_client::local_origin_test_lock();
    let mut peer = local_peer(&["terminal-unfollow"]);
    let box_a = crate::origin::Origin::named("unfollow-box-a");
    let crate::stream_source::Frame::Hello(h) =
        crate::frame_fixtures::our_hello(&["terminal-unfollow"])
    else {
        unreachable!()
    };
    crate::inbound_client::reached(&box_a, &h);
    let (r, _rec) = hub();
    let local = crate::origin::Origin::local();
    let quiet = std::time::Duration::from_millis(300);
    let unfollow = |ticket: &str, machine: &str| {
        (
            "terminal-unfollow".to_string(),
            ticket.to_string(),
            machine.to_string(),
        )
    };
    // ① 界面撤单。
    r.subscribe("w", 1, &box_a, "terminal-screen/t-1", None, 2);
    r.subscribe("w", 2, &box_a, "changed/accounts", None, 2);
    r.stop("w", 1);
    r.stop("w", 2);
    r.stop("w", 1);
    assert_eq!(
        requests_within(&mut peer, quiet).await,
        vec![unfollow("t-1", "unfollow-box-a")]
    );
    // ② 同一个 (webview, 编号) 被重订（页面重载后编号从头来）。
    r.subscribe("w", 3, &local, "terminal-screen/t-2", None, 2);
    r.subscribe("w", 3, &local, "session-lines", None, 2);
    assert_eq!(
        requests_within(&mut peer, quiet).await,
        vec![unfollow("t-2", "")]
    );
    // ③ 页面重载 / 窗口没了：那个 webview 的订阅整份清掉，别的 webview 不动。
    r.subscribe("w", 4, &box_a, "terminal-screen/t-3", None, 2);
    r.subscribe("w", 5, &box_a, "terminal-screen/t-4", None, 2);
    r.subscribe("v", 1, &box_a, "terminal-screen/t-5", None, 2);
    r.drop_webview("w");
    assert_eq!(
        requests_within(&mut peer, quiet).await,
        vec![
            unfollow("t-3", "unfollow-box-a"),
            unfollow("t-4", "unfollow-box-a")
        ]
    );
    r.drop_webview("w");
    assert_eq!(
        requests_within(&mut peer, quiet).await,
        vec![],
        "清过的不再退"
    );
    r.stop("v", 1);
    assert_eq!(
        requests_within(&mut peer, quiet).await,
        vec![unfollow("t-5", "unfollow-box-a")]
    );
    crate::inbound_client::gone(&box_a);
}

// ==== 「在看哪几个会话」（`stream-watch`）====

fn watch_from(sid: &str, seq: u64) -> cmd_wire::sessions::record::watch::WatchFrom {
    cmd_wire::sessions::record::watch::WatchFrom {
        sid: sid.into(),
        path: format!("/p/{sid}.jsonl"),
        seq,
    }
}

/// 名单 ＝ 主窗口在看的那台上的会话 ∪ 那台上有 `session-lines/<sid>` 订阅的会话；主窗口从起来就在、初值是空的（没报过 ＝ 一个都不看，不是全看）。
/// 报了一份不一样的 · 查看窗来了 / 走了 ⇒ 醒一次；同一份再报一遍不醒。
#[tokio::test]
async fn the_watch_list_is_the_main_windows_tabs_plus_the_followed_sessions_per_machine() {
    let (r, _rec) = hub();
    let mut ticks = r.watch_changes();
    r.subscribe("viewer-b", 1, &local(), "session-lines/b", None, 10);
    let set = |v: &[&str]| {
        v.iter()
            .map(|s| s.to_string())
            .collect::<BTreeSet<String>>()
    };
    assert_eq!(
        r.watched(&local()),
        set(&["b"]),
        "主窗口还没报：只有查看窗那一条"
    );
    assert_eq!(
        r.watched(&crate::origin::Origin::named("box")),
        set(&[]),
        "主窗口还没报：别的台是空名单（不是全看）"
    );
    assert!(ticks.has_changed().unwrap());
    ticks.mark_unchanged();

    r.set_main_watch([
        ("<local>".to_string(), "a".to_string()),
        ("box".to_string(), "c".to_string()),
    ]);
    assert!(ticks.has_changed().unwrap());
    ticks.mark_unchanged();
    assert_eq!(r.watched(&local()), set(&["a", "b"]));
    assert_eq!(r.watched(&crate::origin::Origin::named("box")), set(&["c"]));
    assert_eq!(
        r.watched(&crate::origin::Origin::named("far")),
        set(&[]),
        "没在看的那台报空名单"
    );

    r.set_main_watch([
        ("<local>".to_string(), "a".to_string()),
        ("box".to_string(), "c".to_string()),
    ]);
    assert!(!ticks.has_changed().unwrap(), "同一份再报一遍不该醒");

    r.stop("viewer-b", 1);
    assert!(ticks.has_changed().unwrap());
    assert_eq!(r.watched(&local()), set(&["a"]));
}

/// 「从第 seq 行起上流」：留存里 seq 之下那段与 seq 隔着缺口 ⇒ 整段丢、之后更低的行不进（F5 重放的是连着的一段）；
/// 连着的不动。会话流里交一格 `watch`（没 credit 也照交），只给那台、订了那个会话的订阅。
#[tokio::test]
async fn a_watch_point_cuts_the_held_tail_to_one_contiguous_run_and_reaches_its_session() {
    let (r, rec) = hub();
    r.origin_seen(&local(), true);
    r.subscribe("w", 1, &local(), "session-lines", None, 0);
    r.subscribe("viewer-a", 1, &local(), "session-lines/a", None, 0);
    r.subscribe("viewer-b", 1, &local(), "session-lines/b", None, 0);
    r.ready_point(None).await;
    let mut held = lines("a", 0..3);
    held.extend(lines("b", 0..3));
    r.on_line_batch_awaited(held).await;
    rec.clear();

    r.on_watch_from(&local(), vec![watch_from("a", 10), watch_from("b", 3)]);
    assert_eq!(seqs_of(&r, "a"), Vec::<u64>::new(), "隔着缺口的旧尾巴该丢");
    assert_eq!(seqs_of(&r, "b"), vec![0, 1, 2], "连着的不该动");
    r.on_line_batch_awaited(lines("a", 5..6)).await; // 迟到的、比上流点低的
    assert_eq!(
        seqs_of(&r, "a"),
        Vec::<u64>::new(),
        "上流点之下的不该再进留存"
    );

    let got: Vec<(String, u64, String, u64)> = rec
        .0
        .lock()
        .unwrap()
        .iter()
        .flat_map(|(label, id, items)| {
            items.iter().filter_map(move |i| match i {
                WItem::Frame { body, .. } => {
                    let v: serde_json::Value = serde_json::from_slice(&body.0).unwrap();
                    let w = v.get("watch")?;
                    Some((
                        label.clone(),
                        *id,
                        w["sid"].as_str().unwrap().to_string(),
                        w["seq"].as_u64().unwrap(),
                    ))
                }
                _ => None,
            })
        })
        .collect();
    let mut got = got;
    got.sort();
    assert_eq!(
        got,
        vec![
            ("viewer-a".to_string(), 1, "a".to_string(), 10),
            ("viewer-b".to_string(), 1, "b".to_string(), 3),
            ("w".to_string(), 1, "a".to_string(), 10),
            ("w".to_string(), 1, "b".to_string(), 3),
        ],
        "credit 0 也该交到（没 credit 也照交），且只给订了那个会话的"
    );
}

/// 造好的 Codex 样本真走过后端 watcher 的那几帧（`tests/__fixtures__/codex-session-stream.golden.jsonl`，后端
/// `watcher_writer_tests::the_codex_sample_walks_into_the_golden_frames` 写）：壳逐行解得开（宣告 · 行）——
/// 与 Claude 那一家同一条路，壳里不认是哪一家。
#[test]
fn the_codex_sample_frames_decode() {
    const GOLDEN: &str = include_str!("../../__fixtures__/codex-session-stream.golden.jsonl");
    use cmd_wire::frame::Frame;
    let mut added = Vec::new();
    let mut lines = 0;
    let (mut announced_text, mut working_text) = (None, None);
    for l in GOLDEN.lines() {
        match crate::stream_source::decode(l).unwrap_or_else(|_| panic!("壳解不开这一帧：{l}"))
        {
            Frame::SessionAdded(a) => {
                announced_text = Some(a.face.name.clone());
                // 判不出 ⇒ 语气 plain（不是「在跑」那一种）：壳原样转交，不自己补。
                assert_eq!(
                    a.face.tone,
                    cmd_wire::cells::Tone::Plain,
                    "宣告那一帧判不出却用了在跑的语气"
                );
                assert_eq!(
                    a.face.life,
                    cmd_wire::frame::Life::Live { activity: None },
                    "宣告那一帧不说判出了哪一态"
                );
                added.push((a.sid, a.path))
            }
            Frame::SessionStatus(st)
                if st.face.life
                    == cmd_wire::frame::Life::Live {
                        activity: Some(cmd_wire::frame::SessionActivity::Working),
                    } =>
            {
                working_text.get_or_insert(st.face.name.clone());
            }
            Frame::Line(_) => lines += 1,
            _ => {}
        }
    }
    assert_eq!(added.len(), 1, "一条宣告");
    // 宣告不等记录：这一家宣告那一帧判不出在干什么 ⇒ 核心照实写（「读记录中」），不先说「运行中」；壳原样转交。
    assert!(working_text.is_some(), "金样里没有在跑的那一帧 —— 本条空转");
    assert_ne!(
        announced_text, working_text,
        "宣告那一帧判不出却先说了运行中"
    );
    let (_, path) = &added[0];
    assert!(path.as_deref().is_some_and(|p| p.ends_with(".jsonl")));
    assert_eq!(lines, 6);
}

/// 流那一路（文件窗口经 `chan/host.rs` 订的）与界面那一路同一张订阅表：同一格扇给两路；界面那一路的出口不收流那一路的格。
/// 不取、推满起始窗口之后再推 ⇒ 下一次取到之前原位 `Gap`；丢掉流 ⇒ 订阅表里没有它了。
#[tokio::test]
async fn a_stream_subscription_shares_the_table_and_the_credit() {
    use futures::StreamExt as _;
    let (r, rec) = hub();
    let o = crate::origin::Origin::named("stream-a");
    r.origin_seen(&o, true);
    r.subscribe("w", 1, &o, "changed/plan", None, 4);
    let mut s = r.subscribe_stream(&o, "changed/plan", None);
    rec.clear();
    r.changed(&o, "plan", r#"{"key":"/w"}"#.into());
    async fn next(s: &mut futures::stream::BoxStream<'static, WItem>) -> Option<WItem> {
        tokio::time::timeout(std::time::Duration::from_millis(300), s.next())
            .await
            .ok()
            .flatten()
    }
    match next(&mut s).await {
        Some(WItem::Frame { seq: 0, body }) => assert_eq!(body.0, br#"{"key":"/w"}"#),
        other => panic!("流那一路没收到那一格：{other:?}"),
    }
    let to_webview: Vec<(String, u64)> = rec
        .0
        .lock()
        .unwrap()
        .iter()
        .map(|(l, id, _)| (l.clone(), *id))
        .collect();
    assert_eq!(
        to_webview,
        vec![("w".to_string(), 1)],
        "界面那一路收到了流那一路的格"
    );
    // 收到一格就还一格：窗口还是满的。不取，推满窗口再多一格 ⇒ 多的那一格丢、位置照占。
    for i in 0..STREAM_WINDOW + 1 {
        r.changed(&o, "plan", format!(r#"{{"key":"/{i}"}}"#));
    }
    for want in 1..=u64::from(STREAM_WINDOW) {
        match next(&mut s).await {
            Some(WItem::Frame { seq, .. }) => assert_eq!(seq, want),
            other => panic!("第 {want} 格：{other:?}"),
        }
    }
    // 丢掉的那一格不交；取的时候还了 credit ⇒ 原位说丢了哪一段，再没有别的。
    let lost = u64::from(STREAM_WINDOW) + 1;
    assert_eq!(
        next(&mut s).await,
        Some(WItem::Gap {
            from_seq: lost,
            to_seq: Some(lost + 1)
        }),
        "丢过的那一段该原位说"
    );
    assert!(next(&mut s).await.is_none(), "丢掉的那一格不该交");
    drop(s);
    let left: Vec<String> = r
        .inner
        .lock()
        .subs
        .iter()
        .map(|s| s.label.clone())
        .collect();
    assert_eq!(left, vec!["w".to_string()], "丢掉的流还在订阅表里");
}

/// 流那一路认不出的流名 · 带了 `from` ⇒ 原位 `Closed{Peer}`，之后流就完了。
#[tokio::test]
async fn a_stream_subscription_refuses_in_place() {
    use futures::StreamExt as _;
    let (r, _) = hub();
    let o = crate::origin::Origin::named("stream-b");
    for (kind, from) in [
        ("changed/a/b", None),
        ("changed/plan", Some(Cursor(b"1".to_vec()))),
    ] {
        let got: Vec<WItem> = r.subscribe_stream(&o, kind, from).collect().await;
        assert!(
            matches!(got.as_slice(), [WItem::Closed { by: By::Peer(_) }]),
            "{kind}：{got:?}"
        );
    }
}

/// 本机后端那一侧的替身：本机的一帧会话帧原样进账，紧跟它折好的那一格（与生产同一个 `SessionBook::step`，`observe/watcher.rs`）。
fn told_local(
    book: &parking_lot::RwLock<crate::session_book::Book>,
    peer: &mut face_core::book::SessionBook,
    frame: crate::stream_source::Frame,
) -> Vec<crate::session_book::Out> {
    use crate::session_book::In;
    let seats = peer.step(&frame);
    let out = book.write().step(In::Told {
        origin: "<local>".into(),
        frame,
    });
    if let Some(seats) = seats {
        book.write().step(In::Seats {
            origin: "<local>".into(),
            seats,
        });
    }
    out
}

/// 记录文件那一格交界面时：机器是机器类型、怎么了是穷尽的那几样（线上仍是同一串）。
#[test]
fn a_file_notice_carries_a_machine_and_one_of_the_known_changes() {
    let p = crate::ui_contract::SessionFileNoticePayload {
        session_id: "s".into(),
        origin: crate::origin::Origin::local(),
        change: crate::stream_source::FileChange::Truncated,
        said: "x".into(),
    };
    let v = serde_json::to_value(&p).unwrap();
    assert_eq!(v["origin"], "<local>");
    assert_eq!(v["change"], "truncated");
    for (c, w) in [
        (crate::stream_source::FileChange::Gone, "gone"),
        (crate::stream_source::FileChange::Truncated, "truncated"),
        (crate::stream_source::FileChange::Rewritten, "rewritten"),
    ] {
        assert_eq!(serde_json::to_value(c).unwrap(), w);
        assert_eq!(c.as_wire(), w, "日志那一串与线上那一串分了岔");
    }
}
