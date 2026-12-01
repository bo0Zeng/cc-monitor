//! 大记录的骨架落盘 —— 判据（盘上那一层：键 · 版本 · 份数上限）。读多少字节的判据住两个用它的地方
//! （`watcher_prime_tests` 的预读 · `record_scan_tests` 的冷开扫描图）。
//! 家在沙箱的数据目录里（`CCM_DATA_DIR` 指过去），不碰真家目录。

use super::*;
use crate::common::append_read::READ_BLOCK;
use std::path::PathBuf;

/// 一个沙箱数据目录 ＋ 指着它的写句柄。
pub(crate) fn sandbox(tag: &str) -> (PathBuf, Own) {
    let d = test_home::scratch(tag);
    std::fs::create_dir_all(d.join("data")).unwrap();
    let own = Own::issue_roots(&d, &d.join("data"));
    (d, own)
}

impl Skeletons {
    /// 总字节上限 · 每落几份清一回另给（0 当 1）。
    fn bounded(mut self, max_bytes: u64, sweep_every: u32) -> Self {
        self.max_bytes = max_bytes;
        self.sweep_every = sweep_every.max(1);
        self
    }
}

fn mark(len: u64, mtime: Option<u128>, cursor: u64) -> Mark {
    Mark {
        len,
        mtime,
        cursor,
        witness: vec![b'x'; 4],
    }
}

#[test]
fn look_same_only_when_length_and_mtime_both_held() {
    let m = mark(100, Some(7), 90);
    assert_eq!(m.look(100, Some(7)), Look::Same);
    assert_eq!(
        m.look(100, Some(8)),
        Look::Changed,
        "同长、修改时刻变了 ⇒ 改写过"
    );
    assert_eq!(m.look(100, None), Look::Changed, "问不到修改时刻不算没变");
    assert_eq!(m.look(140, Some(9)), Look::Grown);
    assert_eq!(m.look(99, Some(9)), Look::Changed, "变短 ⇒ 整份");
    assert_eq!(mark(100, None, 90).look(100, None), Look::Changed);
}

#[test]
fn a_stored_skeleton_reads_back_and_a_foreign_one_does_not() {
    let (d, own) = sandbox("rt");
    let s = Skeletons::at(own, 0);
    let rec = d.join("a.jsonl");
    assert!(s.load::<Vec<u32>>(&rec).is_none(), "没落过 ⇒ 没有");
    s.store(&rec, &vec![1u32, 2, 3]);
    assert_eq!(s.load::<Vec<u32>>(&rec), Some(vec![1, 2, 3]));
    assert!(
        s.load::<Vec<u32>>(&d.join("b.jsonl")).is_none(),
        "别的路径读到了它"
    );
    // 落点在数据目录的 cache/skeleton 底下，按路径摘要起名。
    let f = d
        .join("data")
        .join("cache")
        .join("skeleton")
        .join(format!("{}.json", digest(&rec)));
    assert!(f.is_file(), "没落在数据目录的 cache/skeleton 底下");
    // 顶层带表里声明的那一版；对不上 ⇒ 当没有（整份重扫）。
    let raw = std::fs::read_to_string(&f).unwrap();
    let top: serde_json::Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(
        top["version"],
        serde_json::json!(VERSION),
        "顶层没带声明的版本"
    );
    std::fs::write(
        &f,
        raw.replace(&format!("\"version\":{VERSION}"), "\"version\":999"),
    )
    .unwrap();
    assert!(s.load::<Vec<u32>>(&rec).is_none(), "认不出的版本也读进来了");
    // 路径对不上（摘要撞了）⇒ 当没有。
    std::fs::write(&f, raw.replace("a.jsonl", "c.jsonl")).unwrap();
    assert!(s.load::<Vec<u32>>(&rec).is_none(), "别人的骨架被认成这一份");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn small_records_are_not_kept_and_the_dir_is_capped() {
    let (d, own) = sandbox("cap");
    assert!(!Skeletons::new(own.clone()).wants(MIN_LEN - 1));
    assert!(Skeletons::new(own.clone()).wants(MIN_LEN));
    let s = Skeletons::at(own, 0);
    // 上一个进程原子写到一半被杀留下的旁名：下一次落的时候删掉。
    let dir = d.join("data").join("cache").join("skeleton");
    std::fs::write(d.join("first.jsonl"), b"").unwrap();
    s.store(&d.join("first.jsonl"), &0);
    let stale = dir.join("x.json.123.ThreadId(1).0.tmp");
    std::fs::write(&stale, b"half").unwrap();
    for i in 0..MAX_FILES + 3 {
        let rec = d.join(format!("r{i}.jsonl"));
        std::fs::write(&rec, b"").unwrap();
        s.store(&rec, &i);
    }
    assert!(!stale.exists(), "写到一半的旁名留着没删");
    let at = |i: usize| dir.join(format!("{}.json", digest(&d.join(format!("r{i}.jsonl")))));
    let kept = (0..MAX_FILES + 3).filter(|&i| at(i).is_file()).count();
    assert_eq!(kept, MAX_FILES, "份数没封顶");
    assert!(at(MAX_FILES + 2).is_file(), "刚写的那一份被删了");
    let _ = std::fs::remove_dir_all(&d);
}

/// 骨架目录除了份数还按总字节封顶：落满之后总字节在界内，刚落的那一份在。
#[test]
fn the_dir_is_capped_by_total_bytes_too() {
    let (d, own) = sandbox("bytes");
    let body = vec![7u32; 2000];
    let dir = d.join("data").join("cache").join("skeleton");
    let one = {
        let s = Skeletons::at(own.clone(), 0);
        // 名字与下面那几份一样长 ⇒ 一份骨架一样大。
        let rec = d.join("bxx.jsonl");
        std::fs::write(&rec, b"").unwrap();
        s.store(&rec, &body);
        let f = dir.join(format!("{}.json", digest(&key_of(&rec))));
        let n = std::fs::metadata(&f).unwrap().len();
        std::fs::remove_file(&f).unwrap();
        n
    };
    let cap = one * 5 + one / 2;
    let s = Skeletons::at(own, 0).bounded(cap, 1);
    let mut last = PathBuf::new();
    for i in 0..12 {
        last = d.join(format!("b{i:02}.jsonl"));
        std::fs::write(&last, b"").unwrap();
        s.store(&last, &body);
    }
    let total: u64 = test_home::list(&dir)
        .iter()
        .map(|n| std::fs::metadata(dir.join(n)).unwrap().len())
        .sum();
    assert!(total <= cap, "总字节 {total} 超了上限 {cap}");
    assert!(total >= one * 5, "删得比要的多：{total}");
    assert!(
        dir.join(format!("{}.json", digest(&key_of(&last))))
            .is_file(),
        "刚落的那一份被删了"
    );
    // 上限比一份还小 ⇒ 只剩刚落的那一份（它不删）。
    let s = s.bounded(one / 2, 1);
    let tiny = d.join("bzz.jsonl");
    std::fs::write(&tiny, b"").unwrap();
    s.store(&tiny, &body);
    let left: Vec<String> = test_home::list(&dir)
        .into_iter()
        .filter(|n| n.ends_with(".json"))
        .collect();
    let mine = format!("{}.json", digest(&key_of(&tiny)));
    assert_eq!(left, vec![mine]);
    let _ = std::fs::remove_dir_all(&d);
}

/// 记录已不在的那几份骨架在收拾时清掉（每落 `sweep_every` 份清一回，头一回落的时候必清）；记录还在的留着、刚落的不删。
#[test]
fn skeletons_whose_record_is_gone_are_swept() {
    let (d, own) = sandbox("sweep");
    let dir = d.join("data").join("cache").join("skeleton");
    let at = |p: &Path| dir.join(format!("{}.json", digest(&key_of(p))));
    let keep = d.join("keep.jsonl");
    let lose = d.join("lose.jsonl");
    for p in [&keep, &lose] {
        std::fs::write(p, b"").unwrap();
    }
    // 每一回都清：记录删了，下一次落之后它那一份就没了。
    let s = Skeletons::at(own.clone(), 0).bounded(SKELETON_MAX_BYTES, 1);
    s.store(&keep, &1);
    s.store(&lose, &2);
    let lose_at = at(&lose);
    std::fs::remove_file(&lose).unwrap();
    let next = d.join("next.jsonl");
    std::fs::write(&next, b"").unwrap();
    s.store(&next, &3);
    assert!(!lose_at.exists(), "记录已不在的那一份没清");
    assert!(at(&keep).is_file(), "记录还在的被清了");
    assert!(at(&next).is_file(), "刚落的被清了");
    // 每落 3 份才清一回：头一回清过，删掉的记录那一份到第三回之前还在。
    let s = Skeletons::at(own, 0).bounded(SKELETON_MAX_BYTES, 3);
    let gone = d.join("gone.jsonl");
    std::fs::write(&gone, b"").unwrap();
    s.store(&gone, &4);
    let gone_at = at(&gone);
    std::fs::remove_file(&gone).unwrap();
    s.store(&keep, &5);
    assert!(gone_at.is_file(), "没到清的那一回就清了");
    s.store(&keep, &6);
    s.store(&keep, &7);
    assert!(!gone_at.exists(), "到了清的那一回没清");
    let _ = std::fs::remove_dir_all(&d);
}

/// 8a b 后续：骨架**按块读写** —— 落的时候边序列化边写，文件是一行行不长于约一块的（`Blocks` 读得动）；
/// 读回来的时候手里不再有整份原文：读那一下多出来的（线程级分配量具数峰值）≤ 解出来的那份 ＋ 三块，改前是 ＋ 整份原文。
#[test]
fn a_skeleton_is_written_in_lines_and_read_back_block_by_block() {
    let (d, own) = sandbox("blocks");
    let s = Skeletons::at(own, 0);
    let rec = d.join("big.jsonl");
    let body: Vec<String> = (0..6_000)
        .map(|i| format!("{i:06}{}", "y".repeat(1_000)))
        .collect();
    s.store(&rec, &body);
    let f = d
        .join("data")
        .join("cache")
        .join("skeleton")
        .join(format!("{}.json", digest(&rec)));
    let raw = std::fs::read(&f).unwrap();
    let longest = raw.split(|&b| b == b'\n').map(<[u8]>::len).max().unwrap();
    assert!(raw.len() > 4 * READ_BLOCK, "夹具要比几块大：{}", raw.len());
    assert!(
        longest <= READ_BLOCK + 4096,
        "最长一行 {longest} 字节，没按块断行"
    );
    drop(raw);
    let base = crate::alloc_probe::reset_peak();
    let got = s.load::<Vec<String>>(&rec).expect("读回来");
    let grew = crate::alloc_probe::peak_since(base);
    let parsed: usize = got.iter().map(|x| x.capacity() + 24).sum::<usize>() + got.capacity() * 24;
    assert_eq!(got, body);
    assert!(
        grew <= parsed + 3 * READ_BLOCK,
        "读的时候多出来 {grew} 字节（解出来的 {parsed}）：还有整份原文的缓冲"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// 读回一份骨架往下读的次数是按块算的，不是按字节：解析器从流里逐字节取，直接读那个 `dyn Read` 就是每个字节一次往下读
/// （587 MB 那份的 15 MB 骨架读回 176 ms，其中 110 ms 花在这上面）。
#[test]
fn a_skeleton_is_parsed_from_the_stream_block_by_block_not_byte_by_byte() {
    struct Counted<'a> {
        inner: &'a [u8],
        reads: usize,
    }
    impl std::io::Read for Counted<'_> {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            self.reads += 1;
            std::io::Read::read(&mut self.inner, buf)
        }
    }
    let body: Vec<String> = (0..20_000)
        .map(|i| format!("{i:06}{}", "z".repeat(40)))
        .collect();
    let raw = serde_json::to_vec(&File {
        version: VERSION,
        path: "/r.jsonl".into(),
        body: &body,
    })
    .unwrap();
    let mut r = Counted {
        inner: &raw,
        reads: 0,
    };
    let got = decode::<Vec<String>>(&mut r).expect("解得出");
    assert_eq!(got.body, body);
    assert!(
        r.reads <= raw.len() / 16_384 + 4,
        "{} 字节往下读了 {} 次：逐字节读的",
        raw.len(),
        r.reads
    );
}

/// 骨架的键是规范路径：经符号链接走出来的路径与规范路径落 / 读的是同一份。
#[cfg(unix)]
#[test]
fn a_symlinked_path_and_the_real_path_share_one_skeleton() {
    let (d, own) = sandbox("key");
    let s = Skeletons::at(own, 0);
    let real = d.join("real");
    std::fs::create_dir_all(&real).unwrap();
    let rec = real.join("r.jsonl");
    std::fs::write(&rec, b"{}\n").unwrap();
    std::os::unix::fs::symlink(&real, d.join("via")).unwrap();
    let via = d.join("via").join("r.jsonl");
    s.store(&via, &1u32);
    assert_eq!(
        s.load::<u32>(&rec.canonicalize().unwrap()),
        Some(1),
        "规范路径读不到经链接落的那一份"
    );
    s.store(&rec.canonicalize().unwrap(), &2u32);
    assert_eq!(
        s.load::<u32>(&via),
        Some(2),
        "经链接的路径读不到规范路径落的那一份"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// 骨架文件名跨版本稳定：钉一个另行独立算出的数（换了算法或起点 ⇒ 盘上已有的骨架全找不着）。
#[test]
fn skeleton_file_digest_is_pinned() {
    assert_eq!(
        digest(Path::new("/h/.cc-monitor/x.jsonl")),
        "2dca13a32d330719784ebdb4b0dff29e"
    );
}
