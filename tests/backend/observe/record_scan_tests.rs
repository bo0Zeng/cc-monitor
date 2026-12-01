//! **一份记录一张扫描图** —— 判据。
//!
//! | # | 判据 | 形状 |
//! |---|---|---|
//! | R1 | 一遍扫出来的 尾段 · 骨架索引 · 用户输入 · 轮次 · 事实 == 各自单扫的那一份（逐格相等，含空行 · 坏行 · 残尾） | 合成记录 |
//! | R2 | 同一份没变 ⇒ 第二次拿到的就是第一次那张（同一个 `Arc`）；追加一行 / 改了修改时刻 ⇒ 重扫、读到新内容 | 真文件 |
//! | R3 | 条数上限：超了先淘汰最久没用的；单张比字节上限还大 ⇒ 不进缓存、一张都不挤（只留事实尾巴；有骨架的家 ⇒ 没变再问不读记录、追加了只读追加的） | 真文件 |
//! | R4 | 几个线程同时冷开同一份 ⇒ 只扫一遍（都拿到同一张） | 真文件、8 线程 |
//! | R10 | 图被挤掉（条数）· 超字节上限不留 ⇒ 留下事实尾巴；再问事实只读追加的那一截，答案同从 0 扫 | 真文件 |
//! | R12 | 预读收下会话只借那一张：缓存里不留整张图、只留事实尾巴；界面留着的照用不挤；预读与界面同时冷开 ⇒ 照界面的留 | 真文件、8 线程 |
//! | R13 | 骨架里没有子运行那几行的原文、整份比那几行小二十倍以上；照骨架补的运行表 ＝ 照原文补的 | 合成记录 |

use super::*;
use std::io::Write as _;
use std::path::PathBuf;
use std::sync::Arc;

impl ScanMap {
    /// 从字节 0 读 `r`，至多读 `len` 字节；`chain` 是这份记录那一家的链事实面（注册表 `RecordFace.chain`）：给了就顺手算主线外清单。
    /// 判据用（产品那一路经 [`RecordScans::get`]，同一个 [`Scan`]）。
    /// `face` 不给 ⇒ 注册表上 `kind` 那一家的记录面、只是不认链（夹具不带父子链：不滤主线外）。家与面仍同一家。
    pub(crate) fn scan_with<R: std::io::BufRead>(
        r: R,
        len: u64,
        kind: &'static str,
        face: Option<crate::agents::RecordFace>,
    ) -> std::io::Result<ScanMap> {
        let family = face.map(|face| Family { kind, face }).or_else(|| {
            Family::of(kind).map(|mut f| {
                f.face.chain = None;
                f
            })
        });
        let mut s = Scan::default();
        s.feed(r, len, family)?;
        Ok(s.done(len))
    }
}

/// 这几条判据的夹具记录照路径认得出那一家（按 sid 找到它的那一路交的同一家）：调用方手里那一根交给扫描图的就是它。
fn fam(p: &std::path::Path) -> Option<Family> {
    crate::agents::record_kind_of(p).and_then(Family::of)
}

impl RecordScans {
    /// 等旁线程上的骨架都落完（判据「重启后」那一步之前用；进程里别处不等它）。
    pub(crate) fn flush(&self) {
        let pending = std::mem::take(&mut *self.writes.lock().unwrap_or_else(|e| e.into_inner()));
        for (p, h) in pending {
            if h.join().is_err() {
                tracing::debug!("skeleton write for {} panicked", p.display());
            }
        }
    }
}

/// 合成一份记录：两轮 · 工具调用与出错的结果 · 收尾 · 空行 · 坏行 · 分叉血缘 · 用量 ＋ 末尾一截残行。
fn fixture(turns: usize) -> String {
    let mut s = String::new();
    s.push_str(r#"{"type":"user","uuid":"f0","forkedFrom":{"sessionId":"s0","messageUuid":"m0"},"timestamp":"2026-10-01T00:00:00.000Z","message":{"role":"user","content":"开头"}}"#);
    s.push('\n');
    for t in 0..turns {
        s.push_str(&format!(r#"{{"type":"user","uuid":"u{t}","timestamp":"2026-10-01T00:{t:02}:00.000Z","message":{{"role":"user","content":"第 {t} 句\n第二行"}}}}"#));
        s.push('\n');
        s.push_str(&format!(r#"{{"type":"assistant","uuid":"a{t}","timestamp":"2026-10-01T00:{t:02}:01.000Z","message":{{"model":"m-x","content":[{{"type":"thinking","thinking":"想"}},{{"type":"text","text":"先看看"}},{{"type":"tool_use","id":"tu{t}","name":"Bash","input":{{"command":"ls"}}}}],"usage":{{"input_tokens":{},"output_tokens":5}}}}}}"#, 100 + t));
        s.push('\n');
        s.push_str(&format!(r#"{{"type":"user","uuid":"r{t}","timestamp":"2026-10-01T00:{t:02}:02.000Z","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"tu{t}","is_error":true,"content":"坏了"}}]}}}}"#));
        s.push('\n');
        s.push_str("\n   \n");
        s.push_str("{not json\n");
        s.push_str(&format!(r#"{{"type":"assistant","uuid":"e{t}","timestamp":"2026-10-01T00:{t:02}:03.000Z","message":{{"model":"m-x","stop_reason":"end_turn","content":[{{"type":"text","text":"**做完了**\n```\ncode\n```\n第二行"}}]}}}}"#));
        s.push('\n');
    }
    s.push_str(r#"{"type":"user","uuid":"torn""#);
    s
}

/// 逐行各问各的（每一样只调它自己那一处口径，不经扫描图）：骨架索引行 · 用户输入 · 轮次，外加 end。
fn each_on_its_own(bytes: &[u8]) -> (Vec<String>, Vec<String>, Vec<String>, u64) {
    let kind = crate::agents::claudecode::AGENT_KIND;
    let (mut index, mut inputs, mut turns) = (Vec::new(), Vec::new(), Vec::new());
    let mut scan = crate::observe::recognize::turns::TurnScan::default();
    let mut lines = crate::observe::lines::Lines::new(bytes, 0);
    let mut line = 0u64;
    while let Some(row) = lines.next().unwrap() {
        let body = row.body();
        let at_line = line;
        if crate::observe::lines::counts(body) {
            line += 1;
            let r = crate::observe::recognize::index_row::test_support::index_row(
                kind,
                body,
                row.at,
                row.whole.len() as u64,
            );
            index.push(serde_json::to_string(&r).unwrap());
        }
        let Some(v) = crate::observe::lines::parse(body) else {
            continue;
        };
        if let Some(mut r) = crate::observe::recognize::user_inputs::user_input_of(
            crate::agents::claudecode::AGENT_KIND,
            &v,
        ) {
            r.at = row.at;
            r.line = at_line;
            inputs.push(serde_json::to_string(&r).unwrap());
        }
        let kind = crate::agents::claudecode::AGENT_KIND;
        let Some(beat) = crate::agents::beat_of(kind, &v) else {
            continue;
        };
        if let Some(t) = scan.line(row.at, at_line, kind, &v, &beat) {
            turns.push(serde_json::to_string(&t).unwrap());
        }
    }
    turns.extend(scan.finish().map(|t| serde_json::to_string(&t).unwrap()));
    (index, inputs, turns, lines.end())
}

#[test]
fn r1_one_pass_equals_each_scan_on_its_own() {
    let text = fixture(3);
    let bytes = text.as_bytes();
    let map = ScanMap::scan_with(
        bytes,
        bytes.len() as u64,
        crate::agents::claudecode::AGENT_KIND,
        None,
    )
    .expect("scan");

    let (want_index, want_inputs, want_turns, want_end) = each_on_its_own(bytes);
    let got_index: Vec<String> = map
        .index
        .iter()
        .map(|r| serde_json::to_string(r).unwrap())
        .collect();
    assert_eq!(got_index, want_index, "骨架索引");
    assert_eq!(map.end, want_end, "end");

    let got_inputs: Vec<String> = map
        .inputs
        .iter()
        .map(|r| serde_json::to_string(r).unwrap())
        .collect();
    assert_eq!(got_inputs, want_inputs, "用户输入");
    assert!(got_inputs.len() >= 3, "夹具里该有几句用户输入");

    let got_turns: Vec<String> = map
        .turns
        .iter()
        .map(|r| serde_json::to_string(r).unwrap())
        .collect();
    assert_eq!(got_turns, want_turns, "轮次");

    let mut want_facts = crate::observe::recognize::facts::SessionFacts::default();
    let mut lines = crate::observe::lines::Lines::new(bytes, 0);
    while let Some(row) = lines.next().unwrap() {
        crate::observe::recognize::facts::note_line(
            &mut want_facts,
            Some(crate::agents::claudecode::AGENT_KIND),
            row.body(),
            row.at,
        );
    }
    assert_eq!(map.facts, want_facts, "事实");
    assert!(
        want_facts.forked_from.is_some() && want_facts.usage.is_some(),
        "夹具该带分叉与用量"
    );

    for n in [0usize, 1, 2, 5, 1000] {
        let want = tail_plan_from(bytes, 0, 0, n).unwrap();
        assert_eq!(map.tail(n), want, "尾段 n={n}");
    }
}

#[test]
fn r2_unchanged_is_a_hit_changed_is_a_rescan() {
    let d = test_home::scratch("r2");
    let p = d.join("s.jsonl");
    std::fs::write(&p, fixture(2)).unwrap();
    let scans = RecordScans::new(4, 64 << 20);
    let a = scans.get(&p, fam(&p)).unwrap();
    let b = scans.get(&p, fam(&p)).unwrap();
    assert!(Arc::ptr_eq(&a, &b), "没变也重扫了");
    let mut f = std::fs::OpenOptions::new().append(true).open(&p).unwrap();
    f.write_all("\n{\"type\":\"user\",\"uuid\":\"late\",\"message\":{\"role\":\"user\",\"content\":\"后来的一句\"}}\n".as_bytes())
        .unwrap();
    drop(f);
    let c = scans.get(&p, fam(&p)).unwrap();
    assert!(!Arc::ptr_eq(&a, &c), "变长了还拿旧的");
    assert!(c.end > a.end);
    assert!(c.inputs.iter().any(|r| r.uuid == "late"), "新内容没读到");
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn r3_entry_cap_evicts_the_least_recent() {
    let d = test_home::scratch("r3");
    let paths: Vec<PathBuf> = (0..3)
        .map(|i| {
            let p = d.join(format!("s{i}.jsonl"));
            std::fs::write(&p, fixture(1 + i)).unwrap();
            p
        })
        .collect();
    let scans = RecordScans::new(2, 64 << 20);
    let a0 = scans.get(&paths[0], fam(&paths[0])).unwrap();
    let a1 = scans.get(&paths[1], fam(&paths[1])).unwrap();
    assert!(
        Arc::ptr_eq(&a0, &scans.get(&paths[0], fam(&paths[0])).unwrap()),
        "0 还在才对"
    );
    let _a2 = scans.get(&paths[2], fam(&paths[2])).unwrap();
    assert!(
        Arc::ptr_eq(&a0, &scans.get(&paths[0], fam(&paths[0])).unwrap()),
        "刚用过的 0 被淘汰了"
    );
    assert!(
        !Arc::ptr_eq(&a1, &scans.get(&paths[1], fam(&paths[1])).unwrap()),
        "最久没用的 1 没被淘汰"
    );
    std::fs::remove_dir_all(&d).ok();
}

/// R3（用户报：一份 65 MiB 的扫描图每进一次缓存就把别的全挤掉）：一份超字节上限 ＋ 两份小的 ⇒ 小的照留、超的那张不进缓存。
/// 超的那张不留，下一问也不回盘重扫整份：有骨架的家 ⇒ 没变读 0 字节；追加了只读追加的 ＋ 见证，读过就落，再问又是 0。
#[test]
fn r3_an_oversized_map_is_not_cached_and_evicts_nothing() {
    let (d, own) = crate::observe::skeleton::tests::sandbox("scan-r3-over");
    let (a, b, big) = (d.join("a.jsonl"), d.join("b.jsonl"), d.join("big.jsonl"));
    std::fs::write(&a, fixture(1)).unwrap();
    std::fs::write(&b, fixture(2)).unwrap();
    std::fs::write(&big, branched(4000)).unwrap(); // 不带残尾：追加的那一截正好是 `more`
    let size = |p: &std::path::Path| {
        RecordScans::new(4, usize::MAX)
            .get(p, fam(p))
            .unwrap()
            .bytes
    };
    let small = size(&a) + size(&b);
    let cap = small + (size(&big) - small) / 2;
    assert!(cap < size(&big), "夹具的大记录不够大");

    let scans = RecordScans::new(4, cap).with_skeletons(Skeletons::at(own, 0));
    let x = scans.get(&a, fam(&a)).unwrap();
    let y = scans.get(&b, fam(&b)).unwrap();
    let before = scans.bytes_read();
    scans.get(&big, fam(&big)).unwrap();
    assert_eq!(
        scans.bytes_read() - before,
        std::fs::metadata(&big).unwrap().len()
    );
    assert!(
        Arc::ptr_eq(&x, &scans.get(&a, fam(&a)).unwrap()),
        "小的 a 被超上限的那张挤掉"
    );
    assert!(
        Arc::ptr_eq(&y, &scans.get(&b, fam(&b)).unwrap()),
        "小的 b 被超上限的那张挤掉"
    );
    assert!(scans.peek(&big).is_none(), "超字节上限的那张进了缓存");

    scans.flush();
    let before = scans.bytes_read();
    scans.get(&big, fam(&big)).unwrap();
    assert_eq!(
        scans.bytes_read() - before,
        0,
        "超上限的没变，再问回盘读了记录"
    );
    let more = "{\"type\":\"user\",\"uuid\":\"late\",\"message\":{\"role\":\"user\",\"content\":\"后来的一句\"}}\n";
    append(&big, more);
    let before = scans.bytes_read();
    let got = scans.get(&big, fam(&big)).unwrap();
    assert_eq!(
        scans.bytes_read() - before,
        more.len() as u64 + crate::observe::skeleton::WITNESS,
        "超上限的追加了，没有只读追加的那一截"
    );
    assert!(got.inputs.iter().any(|r| r.uuid == "late"), "新内容没读到");
    scans.flush();
    let before = scans.bytes_read();
    scans.get(&big, fam(&big)).unwrap();
    assert_eq!(
        scans.bytes_read() - before,
        0,
        "读过追加的那一截没落骨架，再问又读了一遍"
    );
    assert!(Arc::ptr_eq(&x, &scans.get(&a, fam(&a)).unwrap()));
    std::fs::remove_dir_all(&d).ok();
}

/// 超上限那张每问都照骨架起步：骨架整份重写只在读进来的攒够落盘门槛之后，不按问的次数写。
#[test]
fn r3_an_oversized_map_rewrites_its_skeleton_by_bytes_read_not_by_asks() {
    let (d, own) = crate::observe::skeleton::tests::sandbox("scan-r3-over-gate");
    let big = d.join("big.jsonl");
    std::fs::write(&big, branched(4000)).unwrap();
    let more = "{\"type\":\"user\",\"uuid\":\"late\",\"message\":{\"role\":\"user\",\"content\":\"后来的一句\"}}\n";
    let gate = 2 * more.len() as u64 - 1;
    let scans = RecordScans::new(4, 1).with_skeletons(Skeletons::at(own, gate));
    scans.get(&big, fam(&big)).unwrap();
    scans.flush();
    let ask = || {
        let before = scans.bytes_read();
        scans.get(&big, fam(&big)).unwrap();
        scans.flush();
        scans.bytes_read() - before
    };
    let stretch = |n: usize| (n * more.len()) as u64 + crate::observe::skeleton::WITNESS;

    append(&big, more);
    assert_eq!(ask(), stretch(1));
    assert_eq!(ask(), stretch(1), "没攒够门槛就整份重写了骨架");
    append(&big, more);
    assert_eq!(ask(), stretch(2));
    assert_eq!(ask(), 0, "攒够门槛了还没落骨架");
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn r4_concurrent_cold_opens_scan_once() {
    let d = test_home::scratch("r4");
    let p = d.join("s.jsonl");
    std::fs::write(&p, fixture(4000)).unwrap();
    let scans = RecordScans::new(4, 256 << 20);
    let got: Vec<Arc<ScanMap>> = std::thread::scope(|s| {
        let hs: Vec<_> = (0..8)
            .map(|_| s.spawn(|| scans.get(&p, fam(&p)).unwrap()))
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert!(
        got.iter().all(|m| Arc::ptr_eq(m, &got[0])),
        "同时冷开扫了不止一遍"
    );
    std::fs::remove_dir_all(&d).ok();
}

/// R5：只看不扫 —— 没留着 / 变了 ⇒ `None`（调用方走自己那条便宜的路，不等整遍扫描）；留着且没变 ⇒ 那一张。
#[test]
fn r5_peek_never_scans() {
    let d = test_home::scratch("r5");
    let p = d.join("s.jsonl");
    std::fs::write(&p, fixture(1)).unwrap();
    let scans = RecordScans::new(4, 64 << 20);
    assert!(scans.peek(&p).is_none(), "没扫过就有了");
    let a = scans.get(&p, fam(&p)).unwrap();
    assert!(Arc::ptr_eq(&a, &scans.peek(&p).expect("扫过却看不到")));
    std::fs::OpenOptions::new()
        .append(true)
        .open(&p)
        .unwrap()
        .write_all(b"\n")
        .unwrap();
    assert!(scans.peek(&p).is_none(), "变了还交旧的");
    std::fs::remove_dir_all(&d).ok();
}

/// R5：回退重发 ⇒ 扫描图带主线外清单（`history-branch` 读它），「你说过的话」与轮次里不再有被回退掉的那一句。
#[test]
fn r5_retracted_lines_are_listed_and_left_out_of_inputs_and_turns() {
    let rows = [
        r#"{"type":"user","uuid":"u1","parentUuid":null,"timestamp":"2026-10-01T00:00:00.000Z","message":{"role":"user","content":"first ask"}}"#,
        r#"{"type":"assistant","uuid":"a1","parentUuid":"u1","timestamp":"2026-10-01T00:00:01.000Z","message":{"model":"m-x","stop_reason":"end_turn","content":[{"type":"text","text":"ok"}]}}"#,
        r#"{"type":"user","uuid":"u2","parentUuid":"a1","timestamp":"2026-10-01T00:00:02.000Z","message":{"role":"user","content":"old wording"}}"#,
        r#"{"type":"assistant","uuid":"a2","parentUuid":"u2","timestamp":"2026-10-01T00:00:03.000Z","message":{"model":"m-x","stop_reason":"end_turn","content":[{"type":"text","text":"r2"}]}}"#,
        r#"{"type":"user","uuid":"u3","parentUuid":"a1","timestamp":"2026-10-01T00:00:04.000Z","message":{"role":"user","content":"new wording"}}"#,
        r#"{"type":"assistant","uuid":"a3","parentUuid":"u3","timestamp":"2026-10-01T00:00:05.000Z","message":{"model":"m-x","stop_reason":"end_turn","content":[{"type":"text","text":"r3"}]}}"#,
    ];
    let text = rows.join("\n") + "\n";
    let bytes = text.as_bytes();
    let chain = Some(crate::agents::claudecode::RECORDS);
    let map = ScanMap::scan_with(
        bytes,
        bytes.len() as u64,
        crate::agents::claudecode::AGENT_KIND,
        chain,
    )
    .expect("scan");
    assert_eq!(map.off, ["u2", "a2"]);
    let inputs: Vec<&str> = map.inputs.iter().map(|r| r.uuid.as_str()).collect();
    assert_eq!(inputs, ["u1", "u3"]);
    let turns: Vec<&str> = map.turns.iter().map(|t| t.uuid.as_str()).collect();
    assert_eq!(turns, ["u1", "u3"]);
}

/// 一张图的全部样子（线上那几样 ＋ 线上不带、续扫要用的那几格），比「接着扫的」与「整份扫的」用。
fn whole(map: &ScanMap) -> String {
    let rows = |v: &[TurnRow]| -> Vec<String> {
        v.iter()
            .map(|r| {
                format!(
                    "{} {:?} {} {:?}",
                    serde_json::to_string(r).unwrap(),
                    r.pending,
                    r.tail_fold,
                    r.folds
                )
            })
            .collect()
    };
    format!(
        "end {} | starts {:?} | index {} | inputs {} | turns {:?} | off {:?} | facts {:?} | tail {:?}",
        map.end,
        map.starts,
        serde_json::to_string(&map.index).unwrap(),
        serde_json::to_string(&map.inputs).unwrap(),
        rows(&map.turns),
        map.off,
        map.facts,
        map.tail(3),
    )
}

/// 带分叉、带一轮没收尾的合成记录（结构性的假行）；同一次请求写出的两条回复隔着一条工具结果（同一请求替掉前一条要的那一格，线上不带、骨架落它）。
fn branched(turns: usize) -> String {
    let mut s = fixture(turns);
    s.truncate(s.rfind('\n').unwrap() + 1); // 去掉残尾
    s.push_str(r#"{"type":"user","uuid":"b1","parentUuid":"e0","timestamp":"2026-10-01T01:00:00.000Z","message":{"role":"user","content":"回退前那句"}}"#);
    s.push('\n');
    s.push_str(r#"{"type":"user","uuid":"b2","parentUuid":"e0","timestamp":"2026-10-01T01:00:05.000Z","message":{"role":"user","content":"回退后这句"}}"#);
    s.push('\n');
    s.push_str(r#"{"type":"assistant","uuid":"b25","parentUuid":"b2","requestId":"rq","timestamp":"2026-10-01T01:00:05.500Z","message":{"model":"m-x","content":[{"type":"thinking","thinking":"想"},{"type":"tool_use","id":"tq","name":"Bash","input":{"command":"pwd"}}],"usage":{"input_tokens":7,"output_tokens":1}}}"#);
    s.push('\n');
    s.push_str(r#"{"type":"user","uuid":"b26","parentUuid":"b25","timestamp":"2026-10-01T01:00:05.700Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"tq","content":"/w"}]}}"#);
    s.push('\n');
    s.push_str(r#"{"type":"assistant","uuid":"b3","parentUuid":"b26","requestId":"rq","timestamp":"2026-10-01T01:00:06.000Z","message":{"model":"m-x","content":[{"type":"text","text":"还在跑"},{"type":"tool_use","id":"tb","name":"Bash","input":{"command":"ls"}}],"usage":{"input_tokens":7,"output_tokens":3}}}"#);
    s.push('\n');
    s.push_str(r#"{"type":"user","uuid":"b4","parentUuid":"b3","timestamp":"2026-10-01T01:01:00.000Z","message":{"role":"user","content":"下一句"}}"#);
    s.push('\n');
    s.push_str(r#"{"type":"assistant","uuid":"b5","parentUuid":"b4","timestamp":"2026-10-01T01:01:01.000Z","message":{"model":"m-x","content":[{"type":"tool_use","id":"tc","name":"Bash","input":{"command":"ls"}}]}}"#);
    s.push('\n');
    s
}

/// R6（骨架 ＋ 还没收尾那一轮）：在任意一行处停下、把扫到一半的样子（含还没收尾那一轮）落成骨架再读回来、接着扫完 ⇒
/// 与整份一遍扫的逐格相同（主线外清单在后半截才出现时，前半截的用户输入与轮次照新的清单重滤）。
#[test]
fn r6_resuming_from_any_line_through_the_skeleton_equals_one_pass() {
    let text = branched(3);
    let bytes = text.as_bytes();
    let kind = crate::agents::claudecode::AGENT_KIND;
    let chain = Some(crate::agents::claudecode::RECORDS);
    let full = ScanMap::scan_with(bytes, bytes.len() as u64, kind, chain).unwrap();
    assert!(!full.off.is_empty(), "夹具该有主线外的");
    assert!(
        full.turns.iter().any(|t| t.done && !t.folds.is_empty()),
        "夹具该有收了尾、带过程段的一轮"
    );
    let cuts: Vec<usize> = std::iter::once(0)
        .chain(
            bytes
                .iter()
                .enumerate()
                .filter(|(_, b)| **b == b'\n')
                .map(|(i, _)| i + 1),
        )
        .collect();
    for &cut in &cuts {
        let head = ScanMap::scan_with(&bytes[..cut], cut as u64, kind, chain).unwrap();
        let mark = Mark {
            len: cut as u64,
            mtime: None,
            cursor: head.end,
            witness: head.rest.witness.clone(),
        };
        let raw = serde_json::to_vec(&SkelView {
            mark,
            scan: head.view(),
        })
        .unwrap();
        let back: Skel = serde_json::from_slice(&raw).expect("骨架读不回来");
        let start = back.scan.end as usize;
        let mut s = back.scan;
        s.feed(
            &bytes[start..],
            bytes.len() as u64,
            chain.map(|face| Family { kind, face }),
        )
        .unwrap();
        assert_eq!(
            whole(&s.done(bytes.len() as u64)),
            whole(&full),
            "从第 {cut} 字节接着扫的跟一遍扫的不一样"
        );
        // 进程里留着的那张直接接着扫（不过盘）也一样。
        let mut s = head.resume();
        s.feed(
            &bytes[start..],
            bytes.len() as u64,
            chain.map(|face| Family { kind, face }),
        )
        .unwrap();
        assert_eq!(whole(&s.done(bytes.len() as u64)), whole(&full));
    }
}

fn append(p: &std::path::Path, s: &str) {
    let mut f = std::fs::OpenOptions::new().append(true).open(p).unwrap();
    f.write_all(s.as_bytes()).unwrap();
}

/// R7（骨架落盘，数字节）：冷开扫描图照骨架 —— 重启后没变 ⇒ 读 0 字节、图与整份扫的相同；追加 k 字节 ⇒ 读 k ＋ 见证；
/// 改写过（同长）⇒ 整份。进程里留着的那张遇到追加也只读 k ＋ 见证（不再按长度作废整份重扫）。
#[test]
fn r7_cold_scan_reads_nothing_unchanged_and_only_the_appended_bytes() {
    let (d, own) = crate::observe::skeleton::tests::sandbox("scan-r7");
    let p = d.join("s.jsonl");
    let text = branched(4);
    std::fs::write(&p, &text).unwrap();
    let home = || Skeletons::at(own.clone(), 0);
    let probe = crate::observe::skeleton::WITNESS;

    let first = RecordScans::new(4, 64 << 20).with_skeletons(home());
    let a = first.get(&p, fam(&p)).unwrap();
    assert_eq!(first.bytes_read(), text.len() as u64, "头一次读整份");
    first.flush();

    let restarted = RecordScans::new(4, 64 << 20).with_skeletons(home());
    let b = restarted.get(&p, fam(&p)).unwrap();
    assert_eq!(restarted.bytes_read(), 0, "重启后没变，还是读了记录");
    assert_eq!(whole(&b), whole(&a), "照骨架出的图跟扫出来的不一样");

    let more = "{\"type\":\"user\",\"uuid\":\"late\",\"parentUuid\":\"b3\",\"timestamp\":\"2026-10-01T02:00:00.000Z\",\"message\":{\"role\":\"user\",\"content\":\"后来的一句\"}}\n";
    append(&p, more);
    let k = more.len() as u64;
    let grown = RecordScans::new(4, 64 << 20).with_skeletons(home());
    let c = grown.get(&p, fam(&p)).unwrap();
    assert_eq!(grown.bytes_read(), k + probe, "追加 k 字节应只读 k ＋ 见证");
    grown.flush();
    let all = std::fs::read(&p).unwrap();
    let fresh = ScanMap::scan_with(
        &all[..],
        all.len() as u64,
        crate::agents::claudecode::AGENT_KIND,
        Some(crate::agents::claudecode::RECORDS),
    )
    .unwrap();
    assert_eq!(whole(&c), whole(&fresh), "接着骨架扫的跟整份扫的不一样");
    assert!(c.inputs.iter().any(|r| r.uuid == "late"));

    // 进程里留着的那张（不落盘的那一份）：再追加一行，只读新的那一截 ＋ 见证。
    let grown = RecordScans::new(4, 64 << 20);
    grown.get(&p, fam(&p)).unwrap();
    let before = grown.bytes_read();
    let again = more
        .replace("\"late\"", "\"later\"")
        .replace("b3", "late")
        .replace("后来的一句", "再后来一句");
    append(&p, &again);
    let e = grown.get(&p, fam(&p)).unwrap();
    assert_eq!(
        grown.bytes_read() - before,
        again.len() as u64 + probe,
        "留着的那张遇到追加又整份重扫了"
    );
    assert!(e.inputs.iter().any(|r| r.uuid == "later"));

    // 改写（同长、内容变了）⇒ 整份。先让骨架跟上此刻这一份（接着扫的那一截没过回写门槛不会重落 ⇒ 删掉旧的、整份落一份）。
    std::fs::remove_dir_all(d.join("data").join("cache").join("skeleton")).unwrap();
    let caught_up = RecordScans::new(4, 64 << 20).with_skeletons(home());
    caught_up.get(&p, fam(&p)).unwrap();
    caught_up.flush();
    let now = std::fs::read(&p).unwrap();
    let flipped = String::from_utf8(now.clone())
        .unwrap()
        .replace("回退后这句", "回退后那句");
    assert_eq!(flipped.len(), now.len());
    std::fs::write(&p, &flipped).unwrap();
    let f = std::fs::OpenOptions::new().write(true).open(&p).unwrap();
    f.set_modified(std::time::SystemTime::now() + std::time::Duration::from_secs(5))
        .unwrap();
    drop(f);
    let rewritten = RecordScans::new(4, 64 << 20).with_skeletons(home());
    rewritten.get(&p, fam(&p)).unwrap();
    assert_eq!(
        rewritten.bytes_read(),
        now.len() as u64,
        "改写过还照骨架读了"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// 8a b 后续：接着扫完不是每次都重落骨架 —— 接着扫的那一截过了门槛（上一次落盘长度的四分之一，至少 `MIN_LEN`）才落；
/// 没过门槛 ⇒ 盘上那份不动（下一次重启多读这一截 ＋ 见证）。
#[test]
fn r8_the_scan_skeleton_is_rewritten_only_past_the_threshold() {
    let (d, own) = crate::observe::skeleton::tests::sandbox("scan-r8");
    let p = d.join("s.jsonl");
    let text = branched(40);
    std::fs::write(&p, &text).unwrap();
    let home = || Skeletons::at(own.clone(), 0);
    // 盘上那一份照到哪了（读它的 `mark.cursor`）。
    let skel = || {
        home().load::<serde_json::Value>(&p).expect("落过骨架")["mark"]["cursor"]
            .as_u64()
            .unwrap()
    };
    let scans = RecordScans::new(4, 64 << 20).with_skeletons(home());
    scans.get(&p, fam(&p)).unwrap();
    scans.flush();
    let first = skel();
    let line = |u: &str, parent: &str| {
        format!("{{\"type\":\"user\",\"uuid\":\"{u}\",\"parentUuid\":\"{parent}\",\"timestamp\":\"2026-10-01T03:00:00.000Z\",\"message\":{{\"role\":\"user\",\"content\":\"x\"}}}}\n")
    };
    append(&p, &line("n1", "b3"));
    scans.get(&p, fam(&p)).unwrap();
    scans.flush();
    assert!(skel() == first, "追加一行（没过门槛）就整份重落了骨架");
    // 一口气追加过门槛（上一次落盘长度的四分之一以上）⇒ 落一份新的。
    let mut big = String::new();
    let mut prev = "n1".to_string();
    for i in 0..text.len() / 100 {
        let u = format!("m{i}");
        big.push_str(&line(&u, &prev));
        prev = u;
    }
    assert!(big.len() as u64 >= text.len() as u64 / 4);
    append(&p, &big);
    scans.get(&p, fam(&p)).unwrap();
    scans.flush();
    assert!(skel() != first, "过了门槛还没重落");
    let _ = std::fs::remove_dir_all(&d);
}

/// R9（read8b，瓶颈 #5，数字节）：续取（轮次 / 大纲 / 索引从上次的末端续）遇到留着的图而记录又长了 ⇒ 接着扫追加的那一截
/// （读 k ＋ 见证），出的轮次与整份扫的一样。
#[test]
fn r9_a_continuation_extends_the_held_map_by_the_appended_bytes_only() {
    let d = test_home::scratch("r9");
    let p = d.join("s.jsonl");
    std::fs::write(&p, branched(4)).unwrap();
    let scans = RecordScans::new(4, 64 << 20);
    scans.get(&p, fam(&p)).unwrap();
    let before = scans.bytes_read();
    let more = "{\"type\":\"user\",\"uuid\":\"late\",\"parentUuid\":\"b3\",\"timestamp\":\"2026-10-01T02:00:00.000Z\",\"message\":{\"role\":\"user\",\"content\":\"后来的一句\"}}\n";
    append(&p, more);
    let m = scans
        .get(&p, fam(&p))
        .expect("留着的图记录又长了，续取却拿不到");
    assert_eq!(
        scans.bytes_read() - before,
        more.len() as u64 + crate::observe::skeleton::WITNESS,
        "续取把整份又扫了一遍"
    );
    let all = std::fs::read(&p).unwrap();
    let fresh = ScanMap::scan_with(
        &all[..],
        all.len() as u64,
        crate::agents::claudecode::AGENT_KIND,
        Some(crate::agents::claudecode::RECORDS),
    )
    .unwrap();
    assert_eq!(whole(&m), whole(&fresh), "接着扫的跟整份扫的不一样");
    std::fs::remove_dir_all(&d).ok();
}

/// R10（事实尾巴）：扫描图被挤掉（条数上限 · 被一张超字节上限的挤）⇒ 按路径留下事实尾巴；之后记录追加了一截，
/// 再问事实只读追加的那一截 ＋ 见证，答案与此刻从 0 扫的那一份逐格相同（同一请求替掉前一条那一格也接得上）。
/// 尾巴对不上（截断重写）⇒ 整份重扫，答的是新内容。
#[test]
fn r10_an_evicted_map_leaves_a_facts_tail_that_reads_only_the_appended_bytes() {
    let d = test_home::scratch("r10");
    let probe = crate::observe::skeleton::WITNESS;
    let limits = crate::observe::recognize::facts::ContextLimits::default();
    let cold = |p: &std::path::Path| {
        let all = std::fs::read(p).unwrap();
        let mut f = ScanMap::scan_with(
            &all[..],
            all.len() as u64,
            crate::agents::claudecode::AGENT_KIND,
            None,
        )
        .unwrap()
        .facts;
        crate::observe::recognize::facts::settle_limit(&mut f, &limits, None);
        f
    };
    let half = |t: &str| {
        t[..t
            .find("\"uuid\":\"b3\"")
            .and_then(|i| t[..i].rfind('\n'))
            .unwrap()
            + 1]
            .to_string()
    };
    let rest = |t: &str| t[half(t).len()..].to_string();
    let text = branched(3);
    let (a, b) = (d.join("a.jsonl"), d.join("b.jsonl"));
    std::fs::write(&a, half(&text)).unwrap();
    std::fs::write(&b, fixture(1)).unwrap();

    // 条数上限 1：问 b 挤掉 a 的图。
    let scans = RecordScans::new(1, 64 << 20);
    scans.get(&a, fam(&a)).unwrap();
    scans.get(&b, fam(&b)).unwrap();
    append(&a, &rest(&text));
    let before = scans.bytes_read();
    let got = scans.facts(&a, fam(&a), &limits, None).unwrap();
    assert_eq!(
        scans.bytes_read() - before,
        rest(&text).len() as u64 + probe,
        "图被挤掉后再问事实，没有只读追加的那一截"
    );
    assert_eq!(got, cold(&a), "接着尾巴算的跟从 0 扫的不一样");
    assert_eq!(
        got.tokens.as_ref().map(|t| t.requests),
        Some(4),
        "同一请求的两条算成了两次"
    );

    // 超字节上限的不进缓存 ⇒ 也只留尾巴。
    let tiny = RecordScans::new(4, 1);
    std::fs::write(&b, branched(2)).unwrap();
    tiny.facts(&b, fam(&b), &limits, None).unwrap();
    let more = "{\"type\":\"user\",\"uuid\":\"z\",\"message\":{\"role\":\"user\",\"content\":\"再一句\"}}\n";
    append(&b, more);
    let before = tiny.bytes_read();
    assert_eq!(tiny.facts(&b, fam(&b), &limits, None).unwrap(), cold(&b));
    assert_eq!(tiny.bytes_read() - before, more.len() as u64 + probe);

    // 截断重写（比尾巴的游标还短）⇒ 整份重扫。
    std::fs::write(&b, more).unwrap();
    assert_eq!(tiny.facts(&b, fam(&b), &limits, None).unwrap(), cold(&b));
    std::fs::remove_dir_all(&d).ok();
}

/// R10：轮次（你那句 · 每段过程的两头）与用户输入带的行号，就是那一条在骨架索引里的下标（行号只在扫的这一处数）；
/// 夹具里有空行与坏行（不算一行），行号与「第几个物理行」不同。
#[test]
fn r10_turns_folds_and_inputs_carry_the_index_row_of_their_uuid() {
    let text = branched(3);
    let bytes = text.as_bytes();
    let map = ScanMap::scan_with(
        bytes,
        bytes.len() as u64,
        crate::agents::claudecode::AGENT_KIND,
        Some(crate::agents::claudecode::RECORDS),
    )
    .unwrap();
    let mut claimed: Vec<(String, u64)> = Vec::new();
    for t in &map.turns {
        claimed.push((t.uuid.clone(), t.line));
        for f in &t.folds {
            claimed.push((f.after.clone(), f.after_line));
            if let (Some(u), Some(l)) = (&f.until, f.until_line) {
                claimed.push((u.clone(), l));
            }
            assert_eq!(
                f.until.is_some(),
                f.until_line.is_some(),
                "until 与它的行号同有同无"
            );
        }
    }
    for r in &map.inputs {
        claimed.push((r.uuid.clone(), r.line));
    }
    let row_of = |u: &str| {
        map.index
            .iter()
            .position(|r| r.u.as_deref() == Some(u))
            .map(|i| i as u64)
    };
    let want: Vec<(String, u64)> = claimed
        .iter()
        .map(|(u, _)| (u.clone(), row_of(u).expect("那一条不在索引里")))
        .collect();
    assert_eq!(claimed, want, "带的行号与骨架索引里的下标不一样");
    let folds_until = map
        .turns
        .iter()
        .flat_map(|t| &t.folds)
        .filter(|f| f.until.is_some())
        .count();
    assert!(
        map.turns.len() >= 2 && folds_until >= 1,
        "夹具要有几轮、带 until 的过程：{} 轮、{folds_until} 段带 until",
        map.turns.len()
    );
    let physical = |u: &str| {
        text.split('\n')
            .position(|l| l.contains(&format!("\"uuid\":\"{u}\"")))
            .unwrap() as u64
    };
    assert!(
        want.iter().any(|(u, l)| physical(u) != *l),
        "正控：夹具里要有行号与物理行号不同的"
    );
}

/// 照真形状：几轮对话之间夹着这一家不读的簿记行 —— `api-request`（长 `params`，里面是整段对话的副本）·
/// `api-request-blob`（带一条 `message`）；外加一条它认得的簿记行（`permission-mode`）。正文全是占位字。
fn with_unread(turns: usize) -> (String, usize, usize) {
    let filler = "占位".repeat(2000);
    let (mut s, mut known, mut unread) = (String::new(), 0, 0);
    for t in 0..turns {
        s.push_str(&format!(r#"{{"type":"user","uuid":"u{t}","timestamp":"2026-10-01T00:{t:02}:00.000Z","message":{{"role":"user","content":"第 {t} 句"}}}}"#));
        s.push('\n');
        s.push_str(&format!(r#"{{"type":"api-request","sessionId":"s","id":"req{t}","timestamp":"2026-10-01T00:{t:02}:00.500Z","version":"2.1.301","querySource":"repl_main_thread","shapeHash":"h","params":{{"model":"m-x","max_tokens":1,"messages":[{{"role":"user","content":[{{"type":"text","text":"{filler}"}},{{"type":"tool_use","id":"x{t}","name":"Bash","input":{{"command":"ls","run_in_background":true}}}}]}}]}}}}"#));
        s.push('\n');
        s.push_str(&format!(r#"{{"type":"api-request-blob","sessionId":"s","hash":"b{t}","message":{{"role":"user","content":[{{"type":"text","text":"{filler}"}}]}}}}"#));
        s.push('\n');
        s.push_str(&format!(r#"{{"type":"assistant","uuid":"a{t}","parentUuid":"u{t}","timestamp":"2026-10-01T00:{t:02}:01.000Z","message":{{"model":"m-x","stop_reason":"end_turn","content":[{{"type":"text","text":"好"}}],"usage":{{"input_tokens":3,"output_tokens":1}}}}}}"#));
        s.push('\n');
        s.push_str(r#"{"type":"permission-mode","permissionMode":"default","sessionId":"s"}"#);
        s.push('\n');
        known += 3;
        unread += 2;
    }
    (s, known, unread)
}

/// R11：这一家不读的那几类行不整行建树 —— 一遍扫下来建树的次数 ＝ 它认得的那几类行数；
/// 那几行照旧各占一行骨架索引（只有起点与长度），会话事实照旧数它们（认不出、又不成卡的几行）。
#[test]
fn r11_lines_of_types_the_adapter_does_not_read_build_no_tree() {
    let (text, known, unread) = with_unread(3);
    let bytes = text.as_bytes();
    crate::agents::TREE_BUILDS.with(|c| c.set(0));
    crate::agents::LINE_PARSES.with(|c| c.set(0));
    let map = ScanMap::scan_with(
        bytes,
        bytes.len() as u64,
        crate::agents::claudecode::AGENT_KIND,
        Some(crate::agents::claudecode::RECORDS),
    )
    .unwrap();
    let built = crate::agents::TREE_BUILDS.with(std::cell::Cell::get);
    assert_eq!(built as usize, known, "建树的该只有认得的那几类行");
    let parsed = crate::agents::LINE_PARSES.with(std::cell::Cell::get);
    assert_eq!(
        parsed as usize,
        known + unread,
        "每行只从原文解一次（不读的那几行只解身份那几格，之后几问都吃那一份）"
    );
    assert_eq!(map.index.len(), known + unread, "每行各占一行骨架索引");
    let bare: Vec<&super::super::recognize::index_row::IndexRow> = map
        .index
        .iter()
        .filter(|r| {
            let s = &text[r.o as usize..(r.o + r.n) as usize];
            s.starts_with(r#"{"type":"api-request"#)
        })
        .collect();
    assert_eq!(bare.len(), unread);
    for r in bare {
        let want = super::super::recognize::index_row::IndexRow {
            o: r.o,
            n: r.n,
            ..Default::default()
        };
        assert_eq!(*r, want, "不读的那一行只有起点与长度");
    }
    let quiet = map.facts.quiet_unread.as_ref().expect("事实里该数到它们");
    assert_eq!(quiet.count as usize, unread, "认不出、又不成卡的几行");
    assert!(
        map.facts.bg_tasks.is_empty(),
        "请求副本里的后台调用不算这条会话的"
    );
    assert_eq!(map.inputs.len(), 3, "用户输入照旧");
}

/// R12（预读借图不留）：收下一份在跑的会话（[`RecordScans::lend`]）只借那一张、取完就放 —— 缓存里不为它添一张图，只留事实尾巴
/// （之后问事实只读追加的那一截）；界面问过、留着的那一张，预读照用、不挤掉；预读与界面同时冷开同一份 ⇒ 照界面的留。
#[test]
fn r12_a_prime_lends_the_map_and_leaves_only_a_facts_tail() {
    let d = test_home::scratch("r12");
    let probe = crate::observe::skeleton::WITNESS;
    let limits = crate::observe::recognize::facts::ContextLimits::default();
    let p = d.join("p.jsonl");
    std::fs::write(&p, fixture(3)).unwrap();

    let scans = RecordScans::new(4, 64 << 20);
    let (lent, end) = scans.lend(&p, fam(&p), |m| (whole(m), m.end)).unwrap();
    assert!(scans.peek(&p).is_none(), "预读收下会话把整张图留在了缓存里");
    assert_eq!(
        lent,
        whole(&RecordScans::new(4, 64 << 20).get(&p, fam(&p)).unwrap()),
        "借的那张跟界面问的不一样"
    );
    let more = "{\"type\":\"user\",\"uuid\":\"z\",\"message\":{\"role\":\"user\",\"content\":\"再一句\"}}\n";
    append(&p, more);
    let before = scans.bytes_read();
    scans.facts(&p, fam(&p), &limits, None).unwrap();
    // 夹具末尾有一截残行：尾巴的游标停在最后一个整行之后，追加的那一截从那里算起。
    let grown = std::fs::metadata(&p).unwrap().len();
    assert_eq!(
        scans.bytes_read() - before,
        grown - end + probe,
        "预读之后问事实没有照尾巴只读追加的那一截"
    );

    // 界面问过、留着的 ⇒ 预读拿的就是那一张，之后它照样留着。
    let q = d.join("q.jsonl");
    std::fs::write(&q, fixture(2)).unwrap();
    let held = scans.get(&q, fam(&q)).unwrap();
    let before = scans.bytes_read();
    let at = scans.lend(&q, fam(&q), |m| m as *const ScanMap).unwrap();
    assert_eq!(at, Arc::as_ptr(&held), "留着的那张预读没用上");
    assert_eq!(
        scans.bytes_read(),
        before,
        "留着的那张没变，预读还是读了记录"
    );
    assert!(scans.peek(&q).is_some(), "预读把界面留着的那张挤掉了");

    // 借完没留、骨架在旁线程上落 ⇒ 界面接着开照骨架起步：不读记录（等那份骨架落完再读，不撞上没落完的整份重扫）。
    let (sd, own) = crate::observe::skeleton::tests::sandbox("scan-r12");
    let s = sd.join("s.jsonl");
    std::fs::write(&s, branched(40)).unwrap();
    let skel = RecordScans::new(4, 64 << 20).with_skeletons(Skeletons::at(own, 0));
    skel.lend(&s, fam(&s), |_| ()).unwrap();
    let before = skel.bytes_read();
    skel.get(&s, fam(&s)).unwrap();
    assert_eq!(
        skel.bytes_read(),
        before,
        "预读借完、界面再开，没照骨架起步"
    );

    // 同时冷开（一半是预读、一半是界面）⇒ 只扫一遍，留着的就是界面拿到的那张。
    let r = d.join("r.jsonl");
    std::fs::write(&r, fixture(4000)).unwrap();
    let len = std::fs::metadata(&r).unwrap().len();
    for _ in 0..4 {
        let scans = RecordScans::new(4, 256 << 20);
        let asked: Vec<Arc<ScanMap>> = std::thread::scope(|s| {
            let lends: Vec<_> = (0..4)
                .map(|_| s.spawn(|| scans.lend(&r, fam(&r), |m| m.lines()).unwrap()))
                .collect();
            let gets: Vec<_> = (0..4)
                .map(|_| s.spawn(|| scans.get(&r, fam(&r)).unwrap()))
                .collect();
            for h in lends {
                h.join().unwrap();
            }
            gets.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let kept = scans.peek(&r).expect("界面同时问的那张没留下");
        assert!(
            asked.iter().all(|m| Arc::ptr_eq(m, &kept)),
            "界面拿到的不是留着的那张"
        );
        assert!(
            scans.bytes_read() <= 2 * len,
            "同时冷开扫了两遍以上（预读那一趟先完、界面再扫一遍是许的）"
        );
    }
    std::fs::remove_dir_all(&d).ok();
    std::fs::remove_dir_all(&sd).ok();
}

/// 照真形状的派出与交回：派出那次的调用带一段长提示、交回那次的结果带一大段交回的话，外加子运行自己那几行（带 `agentId`、
/// 不说派出 / 收场）。正文全是占位字（[`PAD`]）；`n` 个子运行，最后一个后台派出、还在跑。
fn with_runs(n: usize) -> String {
    let pad = PAD.repeat(1500);
    let mut s = String::new();
    for i in 0..n {
        s.push_str(&format!(r#"{{"type":"user","uuid":"u{i}","timestamp":"2026-10-01T00:{i:02}:00.000Z","message":{{"role":"user","content":"第 {i} 句"}}}}"#));
        s.push('\n');
        s.push_str(&format!(r#"{{"type":"assistant","uuid":"a{i}","parentUuid":"u{i}","timestamp":"2026-10-01T00:{i:02}:01.000Z","message":{{"id":"m{i}","model":"m-x","role":"assistant","content":[{{"type":"tool_use","id":"t{i}","name":"Agent","input":{{"description":"L{i}","subagent_type":"k","prompt":"{pad}"}}}}],"usage":{{"input_tokens":3,"output_tokens":1}}}}}}"#));
        s.push('\n');
        s.push_str(&format!(r#"{{"type":"progress","uuid":"p{i}","timestamp":"2026-10-01T00:{i:02}:02.000Z","data":{{"agentId":"w{i}","text":"{pad}"}}}}"#));
        s.push('\n');
        let status = if i + 1 == n {
            "async_launched"
        } else {
            "completed"
        };
        s.push_str(&format!(r#"{{"type":"user","uuid":"r{i}","parentUuid":"a{i}","timestamp":"2026-10-01T00:{i:02}:03.000Z","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"t{i}","content":"{pad}"}}]}},"toolUseResult":{{"status":"{status}","agentId":"w{i}","content":[{{"type":"text","text":"{pad}"}}]}}}}"#));
        s.push('\n');
    }
    s
}

/// 夹具里只出现在子运行那几行正文里的占位字。
const PAD: &str = "派出占位";

/// R13（骨架不留子运行原文）：预读从骨架起步只要「哪几个子运行派出 / 收场了」那几样 ⇒ 骨架里没有子运行那几行的原文（占位字一个都不在），
/// 整份骨架比那几行原文小得多；照骨架补进运行簿的运行表 ＝ 照整份记录原文补的。
#[test]
fn r13_the_skeleton_keeps_what_the_prime_takes_not_the_child_run_lines() {
    let kind = crate::agents::claudecode::AGENT_KIND;
    let face = Some(crate::agents::claudecode::RECORDS);
    let faces = crate::agents::RunFaces::of(&crate::agents::claudecode::RECORDS);
    let text = with_runs(6);
    let bytes = text.as_bytes();
    let map = ScanMap::scan_with(bytes, bytes.len() as u64, kind, face).unwrap();
    let raw = serde_json::to_string(&SkelView {
        mark: Mark::default(),
        scan: map.view(),
    })
    .unwrap();
    let said: usize = text.lines().filter(|l| faces.hint(l)).map(str::len).sum();
    assert!(said > 0, "正控：夹具里要有说到子运行的行");
    assert!(!raw.contains(PAD), "骨架里留了子运行那几行的原文");
    assert!(
        raw.len() * 20 < said,
        "骨架 {} 字节，没比说到子运行那几行的原文（{said} 字节）小得多",
        raw.len()
    );

    // 照骨架补的运行表 ＝ 照原文补的（骨架读回来再收成图，同界面冷开照骨架起步那一路）。
    let back: Skel = serde_json::from_str(&raw).expect("骨架读不回来");
    let from_skel = back.scan.done(bytes.len() as u64);
    let table = |prime: &dyn Fn(&crate::observe::runs::RunTrack)| {
        let book = Arc::new(crate::observe::runs::RunBook::default());
        let track = crate::observe::runs::RunTrack::new(faces, book.clone());
        prime(&track);
        serde_json::to_string(&book.runs("s")).unwrap()
    };
    let want = table(&|t| {
        t.prime("s", bytes);
    });
    assert!(
        want.contains("w5") && want.contains("L0"),
        "正控：原文补出的运行表该有那几个子运行：{want}"
    );
    let got = table(&|t| {
        t.prime_said("s", from_skel.runs());
    });
    assert_eq!(got, want, "照骨架补的运行表跟照原文补的不一样");
}

/// 尾段那一截的骨架索引：这一份的图不在 ⇒ 从中间某一行起只读那一截，出的行与整份扫图上同一截逐格相等、
/// 末端是最后一个完整行之后（残尾不计），也不为它留一张整图；`take` 回 false ⇒ 停在那一行的起点；图留着 ⇒ 照图切、不再读盘。
#[test]
fn r14_index_rows_from_a_middle_line_read_only_that_stretch() {
    let d = test_home::scratch("r14");
    let p = d.join("s.jsonl");
    let text = fixture(6);
    std::fs::write(&p, &text).unwrap();
    let all = ScanMap::scan_with(
        text.as_bytes(),
        text.len() as u64,
        crate::agents::claudecode::AGENT_KIND,
        Some(crate::agents::claudecode::RECORDS),
    )
    .unwrap();
    let from = all.index[all.index.len() / 2].o;
    let json = |r: &IndexRow| serde_json::to_string(r).unwrap();
    let want: Vec<String> = all.index.iter().filter(|r| r.o >= from).map(json).collect();
    assert!(want.len() > 3 && from > 0, "正控：从中间起要有好几行");

    let scans = RecordScans::new(4, 64 << 20);
    let mut got = Vec::new();
    let end = scans
        .index_rows(&p, fam(&p), from, |r| {
            got.push(json(r));
            true
        })
        .unwrap();
    assert_eq!(got, want, "从中间起出的行与整份扫图上那一截不一样");
    assert_eq!(end, all.end, "末端");
    assert_eq!(
        scans.bytes_read(),
        text.len() as u64 - from,
        "从中间起问却读了那一截之外的"
    );
    assert!(scans.peek(&p).is_none(), "只读一截不该留成一张整图");

    let mut n = 0;
    let stop = scans
        .index_rows(&p, fam(&p), from, |_| {
            n += 1;
            n <= 2
        })
        .unwrap();
    assert_eq!(
        stop,
        all.index.iter().filter(|r| r.o >= from).nth(2).unwrap().o,
        "停在不收的那一行的起点"
    );

    scans.get(&p, fam(&p)).unwrap();
    let before = scans.bytes_read();
    let mut again = Vec::new();
    let end = scans
        .index_rows(&p, fam(&p), from, |r| {
            again.push(json(r));
            true
        })
        .unwrap();
    assert_eq!(again, want, "图留着时照图切的不一样");
    assert_eq!(end, all.end);
    assert_eq!(scans.bytes_read(), before, "图留着还读盘");
    std::fs::remove_dir_all(&d).ok();
}

/// ★ 照路径认不出是哪一家的那份记录（替身家：记录根不在任何历史根底下、文件名谁都不认）⇒ 往下交 `None`，不问哪一家：
/// 每一行照旧各占一行骨架索引（只有起点与长度），用户输入 · 轮次一条不认，事实照空；整份扫 · 从中间起那一截 · 事实尾巴三处同一口径。
#[test]
fn r15_a_record_of_an_unknown_family_asks_no_family() {
    let d = test_home::scratch("r15");
    let p = d.join("p").join("sess-x.ndjson");
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    let text = fixture(2);
    std::fs::write(&p, &text).unwrap();
    assert_eq!(
        crate::agents::record_kind_of(&p),
        None,
        "夹具要的是照路径认不出"
    );
    let len = text.len() as u64;
    let mut s = Scan::default();
    s.feed(text.as_bytes(), len, None).unwrap();
    let map = s.done(len);
    assert!(map.index.len() > 3, "正控：每个可计行照旧各占一行");
    for r in &map.index {
        let want = super::super::recognize::index_row::IndexRow {
            o: r.o,
            n: r.n,
            ..Default::default()
        };
        assert_eq!(*r, want, "认不出那一家 ⇒ 那一行只有起点与长度");
    }
    assert!(map.inputs.is_empty(), "认不出那一家 ⇒ 不认用户输入");
    assert!(map.turns.is_empty(), "认不出那一家 ⇒ 不认轮次");
    let empty = crate::observe::recognize::facts::SessionFacts::default();
    assert_eq!(map.facts, empty, "认不出那一家 ⇒ 事实照空");

    let mut tail = crate::observe::recognize::facts::SessionFacts::default();
    let mut lines = crate::observe::lines::Lines::new(text.as_bytes(), 0);
    while let Some(row) = lines.next().unwrap() {
        crate::observe::recognize::facts::note_line(&mut tail, None, row.body(), row.at);
    }
    assert_eq!(tail, empty, "事实尾巴那一路同口径");

    let json = |r: &IndexRow| serde_json::to_string(r).unwrap();
    let got = RecordScans::new(4, 64 << 20).get(&p, fam(&p)).unwrap();
    assert_eq!(
        got.index.iter().map(json).collect::<Vec<_>>(),
        map.index.iter().map(json).collect::<Vec<_>>(),
        "产品那一路与交 None 的同一张"
    );
    assert_eq!(got.facts, empty);
    let from = map.index[map.index.len() / 2].o;
    let mut mid = Vec::new();
    RecordScans::new(4, 64 << 20)
        .index_rows(&p, fam(&p), from, |r| {
            mid.push(json(r));
            true
        })
        .unwrap();
    let want: Vec<String> = map.index.iter().filter(|r| r.o >= from).map(json).collect();
    assert_eq!(mid, want, "从中间起那一截同口径");

    // 事实尾巴（产品那一路 `follow`）：条数上限 1，问另一份把它的图挤掉、留下尾巴；追加一行再问事实只读那一行，事实照空。
    let limits = crate::observe::recognize::facts::ContextLimits::default();
    let other = d.join("p").join("other.ndjson");
    std::fs::write(&other, "{}\n").unwrap();
    let scans = RecordScans::new(1, 64 << 20);
    scans.get(&p, fam(&p)).unwrap();
    scans.get(&other, fam(&other)).unwrap();
    assert!(scans.peek(&p).is_none(), "正控：它的图被挤掉了");
    let more = "{\"type\":\"user\",\"uuid\":\"late\",\"message\":{\"role\":\"user\",\"content\":\"后来的一句\"}}\n";
    append(&p, more);
    let before = scans.bytes_read();
    let facts = scans.facts(&p, fam(&p), &limits, None).unwrap();
    assert_eq!(
        scans.bytes_read() - before,
        len + more.len() as u64 - map.end + crate::observe::skeleton::WITNESS,
        "正控：走的是事实尾巴（只读尾巴之后的那一截 ＋ 见证）"
    );
    let mut want = empty.clone();
    crate::observe::recognize::facts::settle_limit(&mut want, &limits, None);
    assert_eq!(facts, want, "事实尾巴那一路照空");
    std::fs::remove_dir_all(&d).ok();
}

/// 用户报卡死（30 万行那份切回 tab 每取一页正文 1.5 s）：超字节上限不留的那一份，按行号找起点不为它重建图 ——
/// 头一问造一次图、留下尾巴里的稀疏行起点表；之后每一问照表跳到不晚于要的那一行的最近起点（离它不到 [`MARK_EVERY`] 行），
/// 造图次数不涨、不读记录；追加了只读追加的那一截 ＋ 见证。跳到的起点与整份扫的那张图逐个对得上。
#[test]
fn an_oversized_map_seeks_lines_by_its_marks_without_rebuilding() {
    let (d, own) = crate::observe::skeleton::tests::sandbox("scan-r16");
    let big = d.join("big.jsonl");
    std::fs::write(&big, branched(4000)).unwrap();
    let whole = |p: &std::path::Path| RecordScans::new(4, usize::MAX).get(p, fam(p)).unwrap();
    let scans = RecordScans::new(4, 1).with_skeletons(Skeletons::at(own, 0));
    let check = |map: &ScanMap, k: u64| {
        let (at, n0) = scans.seek_line(&big, fam(&big), k).unwrap();
        let want = k.min(map.lines());
        if want == 0 {
            assert_eq!((at, n0), (0, 0), "第 {k} 行");
            return;
        }
        assert!(
            n0 < want && want - 1 - n0 < MARK_EVERY,
            "第 {k} 行跳到了第 {n0} 行"
        );
        assert_eq!(
            at, map.starts[n0 as usize],
            "第 {k} 行跳到的起点不是第 {n0} 行的"
        );
    };

    let map = whole(&big);
    assert!(map.lines() > 4 * MARK_EVERY, "夹具不够长");
    check(&map, map.lines()); // 头一问：造一次图
    scans.flush();
    // 重建一张图要从头读整份记录 ⇒ 只数读了多少字节就认得出（每问只核一次见证）。
    let read = scans.bytes_read();
    let asks = [
        0,
        1,
        2,
        MARK_EVERY,
        MARK_EVERY + 1,
        map.lines() / 2,
        map.lines() - 1,
        map.lines(),
        map.lines() + 9,
    ];
    for k in asks {
        check(&map, k);
    }
    assert_eq!(
        scans.bytes_read() - read,
        asks.len() as u64 * crate::observe::skeleton::WITNESS,
        "表在手上还读了记录（每问只该核一次见证）"
    );

    // 追加跨过两个起点的那么多行，夹着不算一行的空行（数行同扫描图那一口径）。
    let line = "{\"type\":\"user\",\"uuid\":\"late\",\"message\":{\"role\":\"user\",\"content\":\"后来的一句\"}}\n\n";
    let more = line.repeat(2 * MARK_EVERY as usize + 3);
    append(&big, &more);
    let read = scans.bytes_read();
    let map = whole(&big);
    check(&map, map.lines());
    assert_eq!(
        scans.bytes_read() - read,
        more.len() as u64 + crate::observe::skeleton::WITNESS,
        "追加了没有只读追加的那一截"
    );
    let read = scans.bytes_read();
    let tail = (map.lines() - 2 * MARK_EVERY - 3)..=map.lines() + 1;
    let n = tail.clone().count() as u64;
    for k in tail {
        check(&map, k);
    }
    assert_eq!(
        scans.bytes_read() - read,
        n * crate::observe::skeleton::WITNESS,
        "追加之后表在手上还重建了图"
    );
    std::fs::remove_dir_all(&d).ok();
}

/// 冷开尾段先出（数字节不看墙钟）：一份没骨架的大记录，先只数行 —— 读整份恰一遍、一个字节都不解析，
/// 交出的游标 · 行数 · 见证与整份扫出的那张图相同；之后尾段照行起点表切（逐个与整份扫的那张图相等），
/// 每问只读尾段附近那一截；数完行还算冷（事实那一格整份才定：问事实照整份扫，不拿数行那一份冒充）。
#[test]
fn a_cold_count_reads_the_record_once_and_parses_none_of_it() {
    let (d, own) = crate::observe::skeleton::tests::sandbox("scan-r17");
    let big = d.join("big.jsonl");
    std::fs::write(&big, branched(3000)).unwrap();
    let len = std::fs::metadata(&big).unwrap().len();
    let map = RecordScans::new(4, usize::MAX)
        .get(&big, fam(&big))
        .unwrap();
    let home = Skeletons::at(own, 0);
    let scans = RecordScans::new(4, 64 << 20).with_skeletons(home.clone());
    assert!(scans.cold(&big), "没骨架 · 没图 ⇒ 冷");

    // 解析也记在读的账上 ⇒ 数行读整份恰一遍 ＝ 一个字节都没解析。
    let c = scans.count(&big, fam(&big)).unwrap();
    assert_eq!(scans.bytes_read(), len, "数行不止读了一遍（或解析了记录）");
    assert_eq!(
        (c.end, c.seen, c.lines, c.witness.as_slice()),
        (map.end, len, map.lines(), map.witness()),
        "数行交的跟整份扫的不一样"
    );
    assert_eq!(c.said, None, "这一家的记录不说此刻在干什么");

    let before = scans.bytes_read();
    for n in [1usize, 3, 160, MARK_EVERY as usize + 5] {
        assert_eq!(scans.tail(&big, n).unwrap(), map.tail(n), "尾段 n={n}");
    }
    assert!(
        scans.bytes_read() - before < len / 4,
        "照行起点表切尾段还读了 {} 字节（整份 {len}）",
        scans.bytes_read() - before
    );
    // 要的比一共几行还多 ⇒ 整份都是尾段（从第 0 行起）。
    let n = map.lines() as usize + 10;
    assert_eq!(scans.tail(&big, n).unwrap(), map.tail(n), "尾段 n={n}");
    assert!(scans.cold(&big), "数完行 · 切完尾段还没解析，仍算冷");

    let limits = crate::observe::recognize::facts::ContextLimits::default();
    let at = scans.bytes_read();
    let facts = scans.facts(&big, fam(&big), &limits, None).unwrap();
    let mut want = map.facts.clone();
    crate::observe::recognize::facts::settle_limit(&mut want, &limits, None);
    assert_eq!(facts, want, "事实拿数行那一份冒充了");
    assert_eq!(scans.bytes_read() - at, len, "事实那一问没有整份解析恰一遍");
    assert!(!scans.cold(&big), "图留着 ⇒ 不再冷");
    scans.flush();
    let again = RecordScans::new(4, 64 << 20).with_skeletons(home);
    assert!(!again.cold(&big), "骨架落了 ⇒ 重启后不冷");
    std::fs::remove_dir_all(&d).ok();
}

/// 数行那一趟交的「此刻在干什么」只取尾部一截里最后说的那一件（子运行的不算），与整份扫的相同；尾部那一截里没说 ⇒ 不交（整份读完再定）。
/// 解析的只有那一截。
#[test]
fn a_cold_count_takes_what_the_tail_says_and_nothing_when_it_says_nothing() {
    let (d, own) = crate::observe::skeleton::tests::sandbox("scan-r18");
    let fam = Some(Family {
        kind: crate::agents::codex::AGENT_KIND,
        face: crate::agents::codex::RECORDS,
    });
    let said = |kind: &str| {
        format!("{{\"timestamp\":\"2026-10-10T00:00:02.000Z\",\"type\":\"event_msg\",\"payload\":{{\"type\":\"{kind}\",\"turn_id\":\"t1\"}}}}\n")
    };
    let pad = |n: usize| {
        (0..n)
            .map(|i| format!("{{\"timestamp\":\"2026-10-10T00:00:01.000Z\",\"type\":\"response_item\",\"payload\":{{\"type\":\"message\",\"role\":\"assistant\",\"content\":[{{\"type\":\"output_text\",\"text\":\"{}\"}}]}},\"n\":{i}}}\n", "占".repeat(200)))
            .collect::<String>()
    };
    let window = crate::common::append_read::READ_BLOCK as u64;
    let p = d.join("near.jsonl");
    std::fs::write(&p, pad(6000) + &said("task_started") + &pad(10)).unwrap();
    let len = std::fs::metadata(&p).unwrap().len();
    assert!(len > 3 * window, "夹具不够长");
    let scans = RecordScans::new(4, 64 << 20).with_skeletons(Skeletons::at(own.clone(), 0));
    let c = scans.count(&p, fam).unwrap();
    let whole = RecordScans::new(4, usize::MAX).get(&p, fam).unwrap();
    assert_eq!(c.said, whole.activity(), "尾部那一截说的跟整份扫的不一样");
    assert_eq!(c.said, Some(crate::agents::SessionActivity::Working));
    // 数行读整份恰一遍，多读的就是解析的那一截。
    let parsed = scans.bytes_read() - len;
    assert!(parsed <= window + 1, "解析了 {parsed} 字节，不止尾部那一截");

    // 说的那一行恰好从尾部那一截的起点开始：它是整行，照算。
    let edge = d.join("edge.jsonl");
    let s = said("task_started");
    let rest = window as usize - s.len();
    let filler = format!("{{\"n\":\"{}\"}}\n", "x".repeat(rest - 9));
    assert_eq!(s.len() + filler.len(), window as usize);
    std::fs::write(&edge, pad(10) + &s + &filler).unwrap();
    let scans = RecordScans::new(4, 64 << 20).with_skeletons(Skeletons::at(own.clone(), 0));
    let c = scans.count(&edge, fam).unwrap();
    assert_eq!(
        c.said,
        Some(crate::agents::SessionActivity::Working),
        "起点恰在行首的那一行被当成半行丢了"
    );

    let far = d.join("far.jsonl");
    std::fs::write(&far, said("task_complete") + &pad(8000)).unwrap();
    let scans = RecordScans::new(4, 64 << 20).with_skeletons(Skeletons::at(own, 0));
    let c = scans.count(&far, fam).unwrap();
    assert_eq!(c.said, None, "尾部那一截没说也交了一态");
    std::fs::remove_dir_all(&d).ok();
}
