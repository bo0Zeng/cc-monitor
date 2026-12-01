//! **续扫就地接着扫** —— 判据。
//!
//! | # | 判据 | 形状 |
//! |---|---|---|
//! | S1 | 留着的那张没人攥着、记录追加了几行 ⇒ 接着扫抄进来的行数不超过追加的那几行；图与估算字节同此刻从 0 扫的 | 真文件、40 轮 |
//! | S2 | 旧的那张还有人攥着 ⇒ 抄一份接着扫，旧的那张一格不动；新的同从 0 扫的 | 真文件 |
//! | S3 | 追加的那一截让前面一句成了主线外 ⇒ 用户输入与轮次整份重滤，同从 0 扫的 | 真文件 |

use super::*;
use std::io::Write as _;

impl RecordScans {
    /// 到此刻接着扫 · 收图为扫描图抄过几行（`copied` 那一格）。
    fn rows_copied(&self) -> u64 {
        self.copied.load(Ordering::Relaxed)
    }
}

fn claude() -> Family {
    Family {
        kind: crate::agents::claudecode::AGENT_KIND,
        face: crate::agents::claudecode::RECORDS,
    }
}

/// 一句用户话 ＋ 一条带工具调用的回复 ＋ 结果 ＋ 收尾（`k` 是这一轮的号，`parent` 是上一条的 uuid）。回：几行 · 最后一条的 uuid。
fn turn(s: &mut String, k: usize, parent: &str) -> String {
    let m = k % 60;
    let h = k / 60;
    s.push_str(&format!(r#"{{"type":"user","uuid":"u{k}","parentUuid":"{parent}","timestamp":"2026-10-01T{h:02}:{m:02}:00.000Z","message":{{"role":"user","content":"第 {k} 句"}}}}"#));
    s.push('\n');
    s.push_str(&format!(r#"{{"type":"assistant","uuid":"a{k}","parentUuid":"u{k}","timestamp":"2026-10-01T{h:02}:{m:02}:01.000Z","message":{{"model":"m-x","content":[{{"type":"text","text":"先看看"}},{{"type":"tool_use","id":"t{k}","name":"Bash","input":{{"command":"ls"}}}}],"usage":{{"input_tokens":{},"output_tokens":5}}}}}}"#, 100 + k));
    s.push('\n');
    s.push_str(&format!(r#"{{"type":"user","uuid":"r{k}","parentUuid":"a{k}","timestamp":"2026-10-01T{h:02}:{m:02}:02.000Z","message":{{"role":"user","content":[{{"type":"tool_result","tool_use_id":"t{k}","content":"ok"}}]}}}}"#));
    s.push('\n');
    s.push_str(&format!(r#"{{"type":"assistant","uuid":"e{k}","parentUuid":"r{k}","timestamp":"2026-10-01T{h:02}:{m:02}:03.000Z","message":{{"model":"m-x","stop_reason":"end_turn","content":[{{"type":"text","text":"做完了"}}]}}}}"#));
    s.push('\n');
    format!("e{k}")
}

/// `n` 轮，最后一轮停在调用上没收尾（还开着那一轮续扫要接着用）。
fn record(n: usize) -> String {
    let mut s = String::new();
    let mut last = String::new();
    for k in 0..n {
        last = turn(&mut s, k, &last);
    }
    s.push_str(&format!(r#"{{"type":"user","uuid":"o0","parentUuid":"{last}","timestamp":"2026-10-02T00:00:00.000Z","message":{{"role":"user","content":"还开着"}}}}"#));
    s.push('\n');
    s.push_str(r#"{"type":"assistant","uuid":"o1","parentUuid":"o0","timestamp":"2026-10-02T00:00:01.000Z","message":{"model":"m-x","content":[{"type":"tool_use","id":"to","name":"Bash","input":{"command":"sleep 9"}}]}}"#);
    s.push('\n');
    s
}

fn append(p: &Path, s: &str) {
    let mut f = std::fs::OpenOptions::new().append(true).open(p).unwrap();
    f.write_all(s.as_bytes()).unwrap();
}

/// 一张图逐格摆成一串（比两张图用）。
fn whole(map: &ScanMap) -> String {
    let rows: Vec<String> = map
        .turns
        .iter()
        .map(|r| {
            format!(
                "{} {:?} {} {:?}",
                serde_json::to_string(r).unwrap(),
                r.pending,
                r.tail_fold,
                r.folds
            )
        })
        .collect();
    format!(
        "end {} | starts {:?} | index {} | inputs {} | turns {:?} | off {:?} | runs {:?} | facts {:?} | bytes {}",
        map.end,
        map.starts,
        serde_json::to_string(&map.index).unwrap(),
        serde_json::to_string(&map.inputs).unwrap(),
        rows,
        map.off,
        map.runs,
        map.facts,
        map.bytes,
    )
}

/// 此刻从 0 扫的那一张。
fn fresh(p: &Path) -> ScanMap {
    let all = std::fs::read(p).unwrap();
    let mut s = Scan::default();
    s.feed(&all[..], all.len() as u64, Some(claude())).unwrap();
    s.done(all.len() as u64)
}

const MORE: &str = concat!(
    r#"{"type":"user","uuid":"o2","parentUuid":"o1","timestamp":"2026-10-02T00:00:02.000Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"to","content":"ok"}]}}"#,
    "\n",
    r#"{"type":"assistant","uuid":"o3","parentUuid":"o2","timestamp":"2026-10-02T00:00:03.000Z","message":{"model":"m-x","stop_reason":"end_turn","content":[{"type":"text","text":"收了"}]}}"#,
    "\n",
    r#"{"type":"user","uuid":"o4","parentUuid":"o3","timestamp":"2026-10-02T00:01:00.000Z","message":{"role":"user","content":"再来一句"}}"#,
    "\n",
);

#[test]
fn s1_a_held_map_grows_in_place_without_copying_it() {
    let d = test_home::scratch("scan-resume-s1");
    let p = d.join("s.jsonl");
    std::fs::write(&p, record(40)).unwrap();
    let scans = RecordScans::new(4, 64 << 20);
    let first = scans.get(&p, Some(claude())).unwrap();
    let rows = first.lines();
    assert!(rows > 100, "夹具太小，量不出抄没抄");
    drop(first);
    let mut last = "o4".to_string();
    for round in 0..3 {
        let before = scans.rows_copied();
        let more = if round == 0 {
            MORE.to_string()
        } else {
            let mut s = String::new();
            last = turn(&mut s, 200 + round, &last);
            s
        };
        append(&p, &more);
        let m = scans.get(&p, Some(claude())).unwrap();
        let copied = scans.rows_copied() - before;
        assert!(
            copied <= 4 * 4,
            "第 {round} 趟：追加至多 4 行，接着扫却抄了 {copied} 行（整张约 {rows} 行 × 4 样）"
        );
        assert_eq!(
            whole(&m),
            whole(&fresh(&p)),
            "第 {round} 趟：就地接着扫的跟从 0 扫的不一样"
        );
    }
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn s2_a_map_someone_still_holds_is_copied_and_left_as_it_was() {
    let d = test_home::scratch("scan-resume-s2");
    let p = d.join("s.jsonl");
    std::fs::write(&p, record(6)).unwrap();
    let scans = RecordScans::new(4, 64 << 20);
    let old = scans.get(&p, Some(claude())).unwrap();
    let was = whole(&old);
    let before = scans.rows_copied();
    append(&p, MORE);
    let new = scans.get(&p, Some(claude())).unwrap();
    assert!(!Arc::ptr_eq(&old, &new));
    assert_eq!(whole(&old), was, "攥着的那张被改了");
    assert!(scans.rows_copied() > before, "攥着的那张没抄就接着扫了");
    assert_eq!(
        whole(&new),
        whole(&fresh(&p)),
        "抄一份接着扫的跟从 0 扫的不一样"
    );
    std::fs::remove_dir_all(&d).ok();
}

#[test]
fn s3_a_rewind_in_the_appended_stretch_refilters_everything() {
    let d = test_home::scratch("scan-resume-s3");
    let p = d.join("s.jsonl");
    let mut s = String::new();
    let mut last = String::new();
    for k in 0..4 {
        last = turn(&mut s, k, &last);
    }
    assert_eq!(last, "e3");
    // 回退前那一句接在 e3 上；之后另一句也接在 e3 上 ⇒ 前一句（连同它那一轮）成了主线外。
    let mut gone = String::new();
    turn(&mut gone, 90, "e3");
    std::fs::write(&p, format!("{s}{gone}")).unwrap();
    let scans = RecordScans::new(4, 64 << 20);
    let m = scans.get(&p, Some(claude())).unwrap();
    assert!(m.off.is_empty(), "前提：回退之前没有主线外");
    assert!(m.inputs.iter().any(|r| r.uuid == "u90"));
    drop(m);
    let mut again = String::new();
    turn(&mut again, 91, "e3");
    append(&p, &again);
    let m = scans.get(&p, Some(claude())).unwrap();
    assert!(!m.off.is_empty(), "前提：回退之后有主线外");
    assert!(
        !m.inputs.iter().any(|r| r.uuid == "u90"),
        "回退掉的那一句还在用户输入里"
    );
    assert_eq!(
        whole(&m),
        whole(&fresh(&p)),
        "回退之后接着扫的跟从 0 扫的不一样"
    );
    std::fs::remove_dir_all(&d).ok();
}

/// 一张图的轮次逐条摆成一串（比轮次那一格用）。
fn turns_of(turns: &[TurnRow]) -> Vec<String> {
    turns
        .iter()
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
}

/// S4：超字节上限那一份不进缓存，留下的事实尾巴带轮次那一格；之后问轮次只读追加的那一截 ＋ 见证，
/// 与从 0 扫的逐条相同；追加的那一截里回退 ⇒ 整份重滤，照样相同；改写过（见证对不上）⇒ 整份重扫。
#[test]
fn s4_an_oversized_record_answers_turns_from_its_tail_reading_only_the_appended_stretch() {
    let d = test_home::scratch("scan-resume-s4");
    let p = d.join("s.jsonl");
    std::fs::write(&p, record(40)).unwrap();
    // 字节上限 1：哪一张都放不进，不装骨架 ⇒ 不照尾巴答就只能整份重扫。
    let scans = RecordScans::new(4, 1);
    let first = scans.turns(&p, Some(claude())).unwrap();
    assert_eq!(turns_of(first.turns()), turns_of(&fresh(&p).turns));
    drop(first);
    let len0 = std::fs::metadata(&p).unwrap().len();
    // 追加：收尾 ＋ 一句新的。
    append(&p, MORE);
    let before = scans.bytes_read();
    let got = scans.turns(&p, Some(claude())).unwrap();
    let read = scans.bytes_read() - before;
    let fresh_map = fresh(&p);
    assert_eq!(
        turns_of(got.turns()),
        turns_of(&fresh_map.turns),
        "追加之后照尾巴答的轮次跟从 0 扫的不一样"
    );
    assert_eq!(got.end(), fresh_map.end);
    let room = MORE.len() as u64 + crate::observe::skeleton::WITNESS;
    assert!(
        read <= room,
        "追加 {} 字节，问轮次却读了 {read} 字节（整份 {len0}）",
        MORE.len()
    );
    drop(got);
    // 追加的那一截让 o4 那一句成了主线外（另一句也接在 o3 上）。
    append(
        &p,
        concat!(
            r#"{"type":"user","uuid":"o5","parentUuid":"o3","timestamp":"2026-10-02T00:02:00.000Z","message":{"role":"user","content":"换一句"}}"#,
            "\n"
        ),
    );
    let got = scans.turns(&p, Some(claude())).unwrap();
    let fresh_map = fresh(&p);
    assert!(!fresh_map.off.is_empty(), "前提：回退之后有主线外");
    assert_eq!(
        turns_of(got.turns()),
        turns_of(&fresh_map.turns),
        "回退之后照尾巴答的轮次跟从 0 扫的不一样"
    );
    drop(got);
    // 改写（同长度以外的内容换了）⇒ 见证对不上 ⇒ 整份重扫，照样相同。
    let mut s = String::new();
    turn(&mut s, 0, "");
    turn(&mut s, 1, "e0");
    std::fs::write(&p, &s).unwrap();
    append(&p, MORE);
    let got = scans.turns(&p, Some(claude())).unwrap();
    assert_eq!(
        turns_of(got.turns()),
        turns_of(&fresh(&p).turns),
        "改写之后的轮次跟从 0 扫的不一样"
    );
    std::fs::remove_dir_all(&d).ok();
}
