//! **后端自有状态文件的读三态** —— 判据（原子写那一半的判据随本体住 `platform/fs/own.rs` 的测试）。
//!
//! | # | 判据 | 形状 |
//! |---|---|---|
//! | S1 | 不在 ⇒ `Absent`；是目录 / 超上限 ⇒ `Unreadable`；在且读得懂 ⇒ `Present` | 真文件 |
//! | S6 | 状态读不懂（坏 JSON · 超上限 · 是目录 · 解码拒）⇒ `Unreadable`；缓存同样几样 ⇒ `Absent`；三种读法都一样 | 真文件 |
//! | S7 | 流式读：读得懂 ⇒ `Present`；不在 ⇒ `Absent` | 真文件 |

use super::*;

/// 这几条判据用的读上限：64 字节，超了当读不出来。
const CAP: Cap = Cap {
    bytes: 64,
    over: cap_core::Over::Reject,
};

/// 目录底下留着的旁名（`.tmp` 结尾）。
#[test]
fn s1_three_states() {
    let base = test_home::scratch("s1");
    let p = base.join("x.json");
    assert!(matches!(read_bytes(&p, CAP), Read::Absent));
    std::fs::create_dir(&p).expect("dir in place");
    assert!(matches!(read_bytes(&p, CAP), Read::Unreadable(_)));
    std::fs::remove_dir(&p).expect("rm");
    std::fs::write(&p, vec![b'a'; 65]).expect("seed");
    assert!(
        matches!(read_bytes(&p, CAP), Read::Unreadable(_)),
        "超上限也读进来了"
    );
    std::fs::write(&p, b"{\"a\":1}").expect("seed");
    match read_json::<serde_json::Value>(&p, CAP) {
        Read::Present(v) => assert_eq!(v["a"], 1),
        _ => panic!("读得懂的没读出来"),
    }
    std::fs::write(&p, b"{").expect("seed");
    assert!(matches!(
        read_json::<serde_json::Value>(&p, CAP),
        Read::Unreadable(_)
    ));
    std::fs::remove_dir_all(&base).ok();
}

/// S5：读不出的那一句只带路径与原因词，下层原话（解析器 · 系统）进 `raw`（复制详情）。
#[test]
fn s5_the_sentence_carries_the_reason_word_and_the_raw_words_go_to_the_detail() {
    let base = test_home::scratch("s5");
    let p = base.join("x.json");
    std::fs::write(&p, b"{").expect("seed");
    let Read::Unreadable(s) = read_json::<serde_json::Value>(&p, CAP) else {
        panic!("坏 JSON 没读成读不出");
    };
    let shown = p.display().to_string();
    assert_eq!(
        s.said,
        copy_text("beOwnState.read.notJson", &[("path", &shown)])
    );
    assert!(
        s.raw.as_deref().is_some_and(|r| r.contains("EOF")),
        "解析器原话没进详情：{s:?}"
    );
    std::fs::remove_dir_all(&base).ok();
}

/// 状态的读上限（超了拒收＋回错，同声明表的状态行）。
const fn reject(bytes: u64) -> cap_core::Cap {
    cap_core::Cap {
        bytes,
        over: cap_core::Over::Reject,
    }
}

/// 缓存的读上限（超了跳过＋说清，同声明表的缓存行）。
const fn skip(bytes: u64) -> cap_core::Cap {
    cap_core::Cap {
        bytes,
        over: cap_core::Over::SkipAndSay,
    }
}

// 读三态那几条不看版本：用不带版本的两行。
const STATE: Doc<serde_json::Value> =
    Doc::of(&relay_route_core::Decl::<relay_route_core::State>::foreign(
        ".cc-monitor/x.json",
        relay_route_core::Owner::Machine,
        reject(16),
    ));
const CACHE: Doc<serde_json::Value> = Doc::of(
    &relay_route_core::Decl::<relay_route_core::Cache>::foreign(".cc-monitor/x.json", skip(16)),
);

fn stream_json(r: &mut dyn std::io::Read) -> Result<serde_json::Value, Said> {
    serde_json::from_reader(r).map_err(|e| Said::with_raw("bad".to_string(), e))
}

fn bytes_json(b: Vec<u8>) -> Result<serde_json::Value, Said> {
    serde_json::from_slice(&b).map_err(|e| Said::with_raw("bad".to_string(), e))
}

/// 三种读法各读一遍：（整份 JSON, 自己解, 流式）。
fn read_three(d: &Doc<serde_json::Value>, p: &Path) -> [Read<serde_json::Value>; 3] {
    [
        d.read(p),
        d.read_with(p, bytes_json),
        d.read_stream(p, stream_json),
    ]
}

#[test]
fn s6_state_unreadable_stays_unreadable_and_cache_unreadable_is_absent() {
    let base = test_home::scratch("s6");
    let p = base.join("x.json");
    let seeds: [(&str, Box<dyn Fn()>); 3] = [
        (
            "坏 JSON",
            Box::new(|| std::fs::write(&p, b"{").expect("seed")),
        ),
        (
            "超上限",
            Box::new(|| std::fs::write(&p, vec![b' '; 17]).expect("seed")),
        ),
        (
            "落点是个目录",
            Box::new(|| std::fs::create_dir(&p).expect("dir")),
        ),
    ];
    for (what, seed) in &seeds {
        std::fs::remove_dir(&p).ok();
        std::fs::remove_file(&p).ok();
        seed();
        for r in read_three(&STATE, &p) {
            assert!(matches!(r, Read::Unreadable(_)), "状态 · {what}：{r:?}");
        }
        for r in read_three(&CACHE, &p) {
            assert!(matches!(r, Read::Absent), "缓存 · {what}：{r:?}");
        }
    }
    std::fs::remove_dir(&p).ok();
    std::fs::write(&p, b"1").expect("seed");
    let refuse = |_: Vec<u8>| -> Result<serde_json::Value, Said> { Err("no".to_string().into()) };
    assert!(matches!(STATE.read_with(&p, refuse), Read::Unreadable(_)));
    assert!(matches!(CACHE.read_with(&p, refuse), Read::Absent));
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn s7_streamed_read_reads_and_absent_is_absent() {
    let base = test_home::scratch("s7");
    let p = base.join("x.json");
    for d in [&STATE, &CACHE] {
        assert!(matches!(d.read_stream(&p, stream_json), Read::Absent));
    }
    std::fs::write(&p, b"{\"a\":1}").expect("seed");
    for d in [&STATE, &CACHE] {
        for r in read_three(d, &p) {
            match r {
                Read::Present(v) => assert_eq!(v["a"], 1),
                other => panic!("读得懂的没读出来：{other:?}"),
            }
        }
    }
    std::fs::remove_dir_all(&base).ok();
}

// ── 版本：声明从表取（`Doc::of`），读写口自己管 `version` ──

const V_STATE: relay_route_core::Decl<relay_route_core::State> =
    relay_route_core::Decl::<relay_route_core::State>::json(
        ".cc-monitor/v.json",
        relay_route_core::Owner::Machine,
        2,
        2,
        reject(1024),
    );
const V_CACHE: relay_route_core::Decl<relay_route_core::Cache> =
    relay_route_core::Decl::<relay_route_core::Cache>::json(".cc-monitor/v.json", 2, skip(1024));
const V_UP: relay_route_core::Decl<relay_route_core::State> =
    relay_route_core::Decl::<relay_route_core::State>::json(
        ".cc-monitor/v.json",
        relay_route_core::Owner::Machine,
        3,
        1,
        reject(1024),
    );

#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Shape {
    a: u32,
}

const STATE_V: Doc<Shape> = Doc::of(&V_STATE);
const CACHE_V: Doc<Shape> = Doc::of(&V_CACHE);

/// 1 → 2：`x` 改名 `a`。
fn one_to_two(mut v: serde_json::Value) -> Result<serde_json::Value, Said> {
    let x = v
        .as_object_mut()
        .and_then(|o| o.remove("x"))
        .ok_or_else(|| Said::from("no x".to_string()))?;
    v["a"] = x;
    Ok(v)
}

/// 2 → 3：`a` 翻倍。
fn two_to_three(mut v: serde_json::Value) -> Result<serde_json::Value, Said> {
    let a = v["a"]
        .as_u64()
        .ok_or_else(|| Said::from("no a".to_string()))?;
    v["a"] = serde_json::json!(a * 2);
    Ok(v)
}

const UP: Doc<Shape> = upgrade!(V_UP, [one_to_two, two_to_three]);

fn own_in(base: &Path) -> (crate::platform::fs::Own, crate::platform::fs::OwnPath) {
    std::fs::create_dir_all(base.join("data")).expect("data");
    let own = crate::platform::fs::Own::issue_roots(base, &base.join("data"));
    let dir = own.path("v").expect("dir");
    own.ensure_dir(&dir).expect("mkdir");
    (own, dir)
}

/// V1：状态文件的 `version` 比声明的新 ⇒ `Unreadable`、盘上字节不变；缓存同一份 ⇒ 当没有。
#[test]
fn v1_a_newer_state_is_unreadable_and_untouched_and_a_newer_cache_is_absent() {
    let base = test_home::scratch("v1");
    let p = base.join("v.json");
    let seed = b"{\"version\":3,\"a\":1}\n";
    std::fs::write(&p, seed).expect("seed");
    assert!(
        matches!(STATE_V.read(&p), Read::Unreadable(_)),
        "新版状态被读成了别的"
    );
    assert!(matches!(CACHE_V.read(&p), Read::Absent), "新版缓存没当没有");
    assert_eq!(
        std::fs::read(&p).expect("read back"),
        seed,
        "盘上字节被动了"
    );
    std::fs::remove_dir_all(&base).ok();
}

/// V2：缺 `version` 当 1；读出时 `version` 那一格摘掉再解（`deny_unknown_fields` 的形也读得进）。
#[test]
fn v2_a_missing_version_is_one_and_the_version_cell_is_not_handed_to_the_shape() {
    let base = test_home::scratch("v2");
    let p = base.join("v.json");
    let one: Doc<Shape> = Doc::of(&relay_route_core::Decl::<relay_route_core::State>::json(
        "x",
        relay_route_core::Owner::Machine,
        1,
        1,
        reject(1024),
    ));
    std::fs::write(&p, b"{\"a\":7}").expect("seed");
    assert!(matches!(one.read(&p), Read::Present(Shape { a: 7 })));
    std::fs::write(&p, b"{\"version\":1,\"a\":7}").expect("seed");
    assert!(matches!(one.read(&p), Read::Present(Shape { a: 7 })));
    std::fs::write(&p, b"{\"version\":\"1\",\"a\":7}").expect("seed");
    assert!(
        matches!(one.read(&p), Read::Unreadable(_)),
        "版本不是整数也读进来了"
    );
    std::fs::remove_dir_all(&base).ok();
}

/// V3：在下限与版本之间 ⇒ 依次过升级步（从盘上那一版起）。
#[test]
fn v3_upgrades_run_in_order_from_the_version_on_disk() {
    let base = test_home::scratch("v3");
    let p = base.join("v.json");
    std::fs::write(&p, b"{\"x\":5}").expect("seed");
    assert!(
        matches!(UP.read(&p), Read::Present(Shape { a: 10 })),
        "{:?}",
        UP.read(&p)
    );
    std::fs::write(&p, b"{\"version\":2,\"a\":5}").expect("seed");
    assert!(matches!(UP.read(&p), Read::Present(Shape { a: 10 })));
    std::fs::write(&p, b"{\"version\":3,\"a\":5}").expect("seed");
    assert!(matches!(UP.read(&p), Read::Present(Shape { a: 5 })));
    std::fs::write(&p, b"{\"version\":1,\"y\":5}").expect("seed");
    assert!(
        matches!(UP.read(&p), Read::Unreadable(_)),
        "升级步拒了却读成了别的"
    );
    std::fs::remove_dir_all(&base).ok();
}

/// V4：比下限老 ⇒ 当没有（状态缓存都是），盘上字节不变。
#[test]
fn v4_older_than_the_floor_is_absent() {
    let base = test_home::scratch("v4");
    let p = base.join("v.json");
    std::fs::write(&p, b"{\"version\":1,\"a\":1}").expect("seed");
    assert!(matches!(STATE_V.read(&p), Read::Absent));
    assert!(matches!(CACHE_V.read(&p), Read::Absent));
    assert_eq!(
        std::fs::read(&p).expect("read back"),
        b"{\"version\":1,\"a\":1}"
    );
    std::fs::remove_dir_all(&base).ok();
}

/// V5：写那一口自动带 `version`；盖新版状态 ⇒ 拒、字节不变；盖旧版 ⇒ 原文先留成 `<名>.v<N>`（已有不动）。
#[test]
fn v5_writes_carry_the_version_refuse_a_newer_state_and_keep_an_older_one() {
    let base = test_home::scratch("v5");
    let (own, dir) = own_in(&base);
    let held = own.lock(&dir).expect("lock");
    let p = dir.as_path().join("v.json");
    STATE_V
        .write(&own, &dir, &held, &Shape { a: 1 })
        .expect("fresh write");
    let v: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&p).expect("read")).expect("json");
    assert_eq!(v, serde_json::json!({"version": 2, "a": 1}));

    std::fs::write(&p, b"{\"version\":9,\"a\":1}").expect("seed");
    assert!(
        STATE_V.write(&own, &dir, &held, &Shape { a: 2 }).is_err(),
        "盖了新版状态"
    );
    assert_eq!(std::fs::read(&p).expect("read"), b"{\"version\":9,\"a\":1}");
    CACHE_V
        .write(&own, &dir, &held, &Shape { a: 2 })
        .expect("新版缓存照盖");

    let old = b"{\"x\":4}";
    std::fs::write(&p, old).expect("seed");
    UP.write(&own, &dir, &held, &Shape { a: 3 })
        .expect("over old");
    assert_eq!(
        std::fs::read(dir.as_path().join("v.json.v1")).expect("kept"),
        old
    );
    std::fs::write(&p, b"{\"x\":8}").expect("seed again");
    UP.write(&own, &dir, &held, &Shape { a: 3 })
        .expect("over old again");
    assert_eq!(
        std::fs::read(dir.as_path().join("v.json.v1")).expect("kept"),
        old,
        "已有的旧版被盖了"
    );
    std::fs::remove_dir_all(&base).ok();
}

/// V6：盘上那份状态在却读不懂（不是 JSON · `version` 不是整数 · 超上限 · 是目录）⇒ 写回错，那句与读那一侧同一句；
/// 盘上原样、不留 `.v<N>`。缓存同几样 ⇒ 照写（缓存读不懂本来就当没有）。
#[test]
fn v6_an_unreadable_state_on_disk_refuses_the_write_with_the_read_sentence() {
    const SMALL_STATE: relay_route_core::Decl<relay_route_core::State> =
        relay_route_core::Decl::<relay_route_core::State>::json(
            ".cc-monitor/v.json",
            relay_route_core::Owner::Machine,
            1,
            1,
            reject(64),
        );
    const SMALL_CACHE: relay_route_core::Decl<relay_route_core::Cache> =
        relay_route_core::Decl::<relay_route_core::Cache>::json(".cc-monitor/v.json", 1, skip(64));
    let state: Doc<Shape> = Doc::of(&SMALL_STATE);
    let cache: Doc<Shape> = Doc::of(&SMALL_CACHE);
    let base = test_home::scratch("v6");
    let (own, dir) = own_in(&base);
    let held = own.lock(&dir).expect("lock");
    let p = dir.as_path().join("v.json");
    let seeds: [(&str, Option<Vec<u8>>); 4] = [
        ("not json", Some(b"{".to_vec())),
        (
            "version not an integer",
            Some(b"{\"version\":\"1\"}".to_vec()),
        ),
        ("over the cap", Some(vec![b' '; 65])),
        ("a directory", None),
    ];
    for (what, seed) in &seeds {
        std::fs::remove_dir_all(&p).ok();
        std::fs::remove_file(&p).ok();
        match seed {
            Some(b) => std::fs::write(&p, b).expect("seed"),
            None => std::fs::create_dir(&p).expect("dir in place"),
        }
        let Read::Unreadable(read_said) = state.read(&p) else {
            panic!("{what}：读那一侧没答读不出");
        };
        let Err(write_said) = state.write(&own, &dir, &held, &Shape { a: 1 }) else {
            panic!("{what}：盖掉了一份读不懂的状态");
        };
        assert_eq!(write_said.said, read_said.said, "{what}：写与读说两样");
        match seed {
            Some(b) => assert_eq!(
                &std::fs::read(&p).expect("read back"),
                b,
                "{what}：盘上字节被动了"
            ),
            None => assert!(p.is_dir(), "{what}：目录被动了"),
        }
        assert!(
            !dir.as_path().join("v.json.v1").exists(),
            "{what}：留了旁件"
        );
    }
    for (what, seed) in &seeds[..3] {
        std::fs::remove_dir_all(&p).ok();
        std::fs::write(&p, seed.as_ref().expect("bytes")).expect("seed");
        cache
            .write(&own, &dir, &held, &Shape { a: 2 })
            .unwrap_or_else(|e| panic!("{what}：缓存没照写：{e:?}"));
    }
    std::fs::remove_dir_all(&base).ok();
}

// ── 账本型（`Ledger` · `Journal`）──────────────────────────────────────────
//
// | # | 判据 |
// |---|---|
// | L1 | 没变不写：改动列表空 ⇒ 一个字节不写、盘上两份都不在 |
// | L2 | 第一写（底本不在）整份写底本；之后 N 次变动日志 N 行，每次写的字节 ＝ 那一行，底本的文件节点不换 |
// | L3 | 压实之后底本与 `Doc::write` 那一份逐字节相同、日志不在；读回同一份 |
// | L4 | 日志末尾半行不认；下一写先压实（整份写底本、删日志），读回含这一写 |
// | L5 | 压实写完底本没删日志（崩在当中）⇒ 旧行指纹对不上、不认，读回与崩之前同一份 |
// | L6 | 底本是读得懂的旧版 ⇒ 第一写压实、原文照字节留 `.v<N>` |
// | L7 | 读：戳没动交回上一份本身；日志只变长只读新加那截；底本换过读回新底本；日志一整行读不懂 ⇒ 读不懂、`change` 不写 |
// | J1 | `Journal`：半行不认；末尾有半行的追加整份换掉（丢半行）；平常追加只写那一行 |
// | J3 | 超读上限：打开来读 · 记一条 · 读日志新加那截三处回同一句（路径 ＋ 上限 ＋ 实际长度） |
// | L11 | 散行：指纹对不上此刻底本的行依次交回改动；读不懂的行跳过；对得上的不交；只读 |
// | L12 | 压实前收散行：有散行 ⇒ `replace` 写之前交给 `Fold` 那一口、补回的进底本；缺省那一口 ⇒ 照交来的那一份写 |

/// 账本型判据用的那一形：一张计数表 ＋ 一段垫底（撑出底本长度）。
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(super) struct Tally {
    #[serde(default)]
    pub(super) pad: String,
    #[serde(default)]
    pub(super) n: std::collections::BTreeMap<String, u64>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) enum Bump {
    Set(String, u64),
}

impl Fold for Tally {
    type Change = Bump;
    fn apply(&mut self, c: Bump) {
        match c {
            Bump::Set(k, v) => {
                self.n.insert(k, v);
            }
        }
    }
}

pub(super) const T_BASE: relay_route_core::Decl<relay_route_core::State> =
    relay_route_core::Decl::<relay_route_core::State>::json(
        ".cc-monitor/t.json",
        relay_route_core::Owner::Machine,
        1,
        1,
        reject(16 << 20),
    );
pub(super) const T_JOURNAL: relay_route_core::Decl<relay_route_core::State> =
    relay_route_core::Decl::<relay_route_core::State>::foreign(
        ".cc-monitor/t.journal",
        relay_route_core::Owner::Machine,
        reject(16 << 20),
    );
pub(super) const TL: Ledger<Tally> = Ledger::of(&T_BASE, &T_JOURNAL);

/// 改一下：`k` 置成 `v`（已是 ⇒ 改动列表空）。
pub(super) fn set(
    own: &crate::platform::fs::Own,
    dir: &crate::platform::fs::OwnPath,
    prev: Option<&Loaded<Tally>>,
    k: &str,
    v: u64,
) -> (Loaded<Tally>, Landed) {
    let held = own.lock(dir).expect("lock");
    let ((), now, landed) = TL
        .change(own, dir, &held, prev, |t| {
            let same = t.n.get(k) == Some(&v);
            (
                (),
                if same {
                    vec![]
                } else {
                    vec![Bump::Set(k.into(), v)]
                },
            )
        })
        .expect("change");
    (now, landed)
}

fn len_of(p: &Path) -> u64 {
    std::fs::metadata(p).map_or(0, |m| m.len())
}

#[cfg(unix)]
fn node_of(p: &Path) -> u64 {
    std::os::unix::fs::MetadataExt::ino(&std::fs::metadata(p).expect("meta"))
}
#[cfg(not(unix))]
fn node_of(p: &Path) -> Vec<u8> {
    std::fs::read(p).expect("read")
}

/// （底本, 日志）两份的路径。
fn t_paths(dir: &crate::platform::fs::OwnPath) -> (std::path::PathBuf, std::path::PathBuf) {
    let b = dir.as_path().join("t.json");
    let j = TL.journal_of(&b);
    (b, j)
}

#[test]
fn l1_no_change_writes_nothing() {
    let base = test_home::scratch("l1");
    let (own, dir) = own_in(&base);
    let (b, j) = t_paths(&dir);
    let held = own.lock(&dir).expect("lock");
    let ((), _, landed) = TL
        .change(&own, &dir, &held, None, |_| ((), vec![]))
        .expect("change");
    assert_eq!(landed, Landed::default(), "没变也写了");
    assert!(!b.exists() && !j.exists(), "没变也落了文件");
    drop(held);
    let (l, _) = set(&own, &dir, None, "a", 1);
    let (_, landed) = set(&own, &dir, Some(&l), "a", 1);
    assert_eq!(landed.bytes(), 0, "同一份事实再来又写了");
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn l2_n_changes_append_n_lines_and_leave_the_base_alone() {
    let base = test_home::scratch("l2");
    let (own, dir) = own_in(&base);
    let (b, j) = t_paths(&dir);
    let (mut l, first) = set(&own, &dir, None, "a", 1);
    assert_eq!(first.appended, 0);
    assert_eq!(first.rewrote, len_of(&b), "底本不在那一写没整份写底本");
    let node = node_of(&b);
    let mut sum = 0;
    for i in 0..5u64 {
        let (next, landed) = set(&own, &dir, Some(&l), &format!("k{i}"), i);
        assert_eq!(landed.rewrote, 0, "第 {i} 次变动整份写了");
        assert!(landed.appended > 0);
        sum += landed.appended;
        assert_eq!(len_of(&j), sum, "日志长不等于追加的字节之和");
        l = next;
    }
    let lines = std::fs::read_to_string(&j).expect("journal");
    assert_eq!(lines.lines().count(), 5, "5 次变动不是 5 行");
    assert_eq!(node_of(&b), node, "底本被换了");
    let back = TL.load(&b, None).expect("load");
    assert_eq!(*back.book, *l.book, "读回的与写的不同");
    assert_eq!(back.book.n.len(), 6);
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn l3_compaction_equals_a_whole_write_and_drops_the_journal() {
    let base = test_home::scratch("l3");
    let (own, dir) = own_in(&base);
    let (b, j) = t_paths(&dir);
    let mut l = set(&own, &dir, None, "a", 1).0;
    for i in 0..3u64 {
        l = set(&own, &dir, Some(&l), &format!("k{i}"), i).0;
    }
    let held = own.lock(&dir).expect("lock");
    let (after, landed) = TL
        .replace(&own, &dir, &held, Tally::clone(&l.book))
        .expect("compact");
    assert!(!j.exists(), "压实之后日志还在");
    assert_eq!(landed.rewrote, len_of(&b));
    let other = dir.join("whole").expect("whole");
    own.ensure_dir(&other).expect("mkdir");
    let held2 = own.lock(&other).expect("lock");
    TL.base
        .write(&own, &other, &held2, &l.book)
        .expect("whole write");
    assert_eq!(
        std::fs::read(&b).expect("base"),
        std::fs::read(other.as_path().join("t.json")).expect("whole"),
        "压实那一份与整份写那一份不同"
    );
    assert_eq!(*TL.load(&b, None).expect("load").book, *after.book);
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn l4_a_half_line_is_not_read_and_the_next_write_compacts() {
    let base = test_home::scratch("l4");
    let (own, dir) = own_in(&base);
    let (b, j) = t_paths(&dir);
    let mut l = set(&own, &dir, None, "a", 1).0;
    l = set(&own, &dir, Some(&l), "b", 2).0;
    let before = Tally::clone(&l.book);
    {
        use std::io::Write as _;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&j)
            .expect("open");
        f.write_all(b"{\"base\":1,\"changes\":[{\"Set\":[\"c\",")
            .expect("half");
    }
    assert_eq!(*TL.load(&b, None).expect("load").book, before, "半行被认了");
    let (now, landed) = set(&own, &dir, Some(&l), "d", 4);
    assert!(
        landed.rewrote > 0 && landed.appended == 0,
        "有半行却没压实：{landed:?}"
    );
    assert!(!j.exists(), "压实之后日志还在");
    let back = TL.load(&b, None).expect("load");
    assert_eq!(*back.book, *now.book);
    assert_eq!(back.book.n.get("d"), Some(&4));
    assert_eq!(back.book.n.get("c"), None, "半行里的改动进来了");
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn l5_a_crash_between_base_and_journal_delete_reads_back_the_same() {
    let base = test_home::scratch("l5");
    let (own, dir) = own_in(&base);
    let (b, j) = t_paths(&dir);
    let mut l = set(&own, &dir, None, "a", 1).0;
    for i in 0..3u64 {
        l = set(&own, &dir, Some(&l), &format!("k{i}"), i + 10).0;
    }
    let journal = std::fs::read(&j).expect("journal");
    let held = own.lock(&dir).expect("lock");
    let (after, _) = TL
        .replace(&own, &dir, &held, Tally::clone(&l.book))
        .expect("compact");
    drop(held);
    // 崩在当中：新底本写成了，日志没删。旧行还按旧底本的指纹。
    std::fs::write(&j, &journal).expect("journal back");
    // 旧行若被认，`k0` 会被改回 10；先把新底本里的 `k0` 改掉再比。
    let (moved, _) = set(&own, &dir, Some(&after), "k0", 99);
    let back = TL.load(&b, None).expect("load");
    assert_eq!(back.book.n.get("k0"), Some(&99), "旧日志行被认了");
    assert_eq!(*back.book, *moved.book);
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn l6_an_older_base_is_compacted_on_the_first_write_and_kept() {
    let base = test_home::scratch("l6");
    let (own, dir) = own_in(&base);
    const V2: relay_route_core::Decl<relay_route_core::State> =
        relay_route_core::Decl::<relay_route_core::State>::json(
            ".cc-monitor/t.json",
            relay_route_core::Owner::Machine,
            2,
            1,
            reject(16 << 20),
        );
    fn one_two(v: serde_json::Value) -> Result<serde_json::Value, Said> {
        Ok(v)
    }
    const L2: Ledger<Tally> = Ledger::with(upgrade!(V2, [one_two]), &T_JOURNAL);
    let b = dir.as_path().join("t.json");
    let old = b"{\"version\":1,\"pad\":\"\",\"n\":{\"a\":1}}\n";
    std::fs::write(&b, old).expect("seed");
    let held = own.lock(&dir).expect("lock");
    let ((), now, landed) = L2
        .change(&own, &dir, &held, None, |_| {
            ((), vec![Bump::Set("b".into(), 2)])
        })
        .expect("change");
    assert!(landed.rewrote > 0 && landed.appended == 0, "旧版底本没压实");
    assert_eq!(
        std::fs::read(dir.as_path().join("t.json.v1")).expect("kept"),
        old,
        "旧版原文没照字节留下"
    );
    let back: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&b).expect("base")).expect("json");
    assert_eq!(back["version"], 2);
    assert_eq!(now.book.n.get("a"), Some(&1));
    std::fs::remove_dir_all(&base).ok();
}

#[test]
fn l7_reads_reuse_tail_and_refuse() {
    let base = test_home::scratch("l7");
    let (own, dir) = own_in(&base);
    let (b, j) = t_paths(&dir);
    let mut l = set(&own, &dir, None, "a", 1).0;
    l = set(&own, &dir, Some(&l), "b", 2).0;
    // 戳没动 ⇒ 交回上一份本身。
    let again = TL.load(&b, Some(&l)).expect("load");
    assert!(
        std::sync::Arc::ptr_eq(&again.book, &l.book),
        "戳没动也重读了"
    );
    // 日志只变长 ⇒ 只读新加那截：把已读过的那一行原地涂成读不懂的同长字节，整份重读会读不懂。
    let seen = Loaded::clone(&l);
    let other = set(&own, &dir, Some(&l), "c", 3).0;
    let mut bytes = std::fs::read(&j).expect("journal");
    let first = bytes.iter().position(|c| *c == b'\n').expect("a line");
    bytes[..first].iter_mut().for_each(|c| *c = b'x');
    {
        use std::io::{Seek as _, Write as _};
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .open(&j)
            .expect("open");
        f.seek(std::io::SeekFrom::Start(0)).expect("seek");
        f.write_all(&bytes[..first]).expect("smear");
    }
    let tailed = TL.load(&b, Some(&seen)).expect("只读新加那截却读不通");
    assert_eq!(tailed.book.n.get("c"), Some(&3), "新加那截没读进来");
    assert!(TL.load(&b, None).is_err(), "整份重读该读不懂（垫的那一行）");
    // 日志一整行读不懂 ⇒ `change` 不写。
    let journal = std::fs::read(&j).expect("journal");
    let base_bytes = std::fs::read(&b).expect("base");
    let held = own.lock(&dir).expect("lock");
    assert!(TL
        .change(&own, &dir, &held, None, |_| (
            (),
            vec![Bump::Set("z".into(), 9)]
        ))
        .is_err());
    drop(held);
    assert_eq!(
        std::fs::read(&j).expect("journal"),
        journal,
        "读不懂的日志被动了"
    );
    assert_eq!(
        std::fs::read(&b).expect("base"),
        base_bytes,
        "读不懂时底本被动了"
    );
    // 底本换过 ⇒ 读回新底本那一份（日志行指纹对不上不认）。
    std::fs::remove_file(&j).expect("rm");
    std::fs::write(&b, b"{\"version\":1,\"pad\":\"\",\"n\":{\"q\":7}}\n").expect("swap");
    let swapped = TL.load(&b, Some(&other)).expect("load");
    assert_eq!(swapped.book.n.get("q"), Some(&7));
    assert_eq!(swapped.book.n.get("a"), None, "底本换过还照旧的");
    std::fs::remove_dir_all(&base).ok();
}

const J_DECL: relay_route_core::Decl<relay_route_core::State> =
    relay_route_core::Decl::<relay_route_core::State>::foreign(
        ".cc-monitor/j/<sid>.jsonl",
        relay_route_core::Owner::Session,
        reject(1 << 20),
    );
const J: Journal = Journal::of(&J_DECL);

#[test]
fn j1_journal_ignores_half_lines_and_replaces_them_on_append() {
    let base = test_home::scratch("j1");
    let (own, dir) = own_in(&base);
    let at = dir.join("s.jsonl").expect("at");
    let held = own.lock(&dir).expect("lock");
    let w = J.record(&own, &at, &held, b"{\"a\":1}").expect("append");
    assert_eq!(
        w,
        Landed {
            appended: 8,
            rewrote: 0
        }
    );
    let node = node_of(at.as_path());
    let w = J.record(&own, &at, &held, b"{\"a\":2}").expect("append");
    assert_eq!(w.appended, 8, "平常追加写的不止那一行");
    assert_eq!(node_of(at.as_path()), node, "平常追加整份换了");
    {
        use std::io::Write as _;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(at.as_path())
            .expect("open");
        f.write_all(b"{\"a\":").expect("half");
    }
    let Read::Present(rows) = J.read_lines(at.as_path()) else {
        panic!("读不出")
    };
    assert_eq!(rows, vec!["{\"a\":1}", "{\"a\":2}"], "半行被认了");
    let w = J.record(&own, &at, &held, b"{\"a\":3}").expect("append");
    assert!(w.rewrote > 0, "末尾有半行的追加没整份换");
    assert_eq!(
        std::fs::read_to_string(at.as_path()).expect("read"),
        "{\"a\":1}\n{\"a\":2}\n{\"a\":3}\n"
    );
    let w = J
        .replace(&own, &at, &held, &["{\"a\":3}".to_string()])
        .expect("rewrite");
    assert_eq!(w.rewrote, 8);
    assert_eq!(
        std::fs::read_to_string(at.as_path()).expect("read"),
        "{\"a\":3}\n"
    );
    std::fs::remove_dir_all(&base).ok();
}

/// L8：指纹对不上的旧行连形状都不看（换过版本的旧行不拖成读不懂）；指纹对上却解不开 ⇒ 读不懂。
#[test]
fn l8_stale_lines_are_not_parsed_but_a_matching_bad_line_is_unreadable() {
    let base = test_home::scratch("l8");
    let (own, dir) = own_in(&base);
    let (b, j) = t_paths(&dir);
    let l = set(&own, &dir, None, "a", 1).0;
    std::fs::write(
        &j,
        b"{\"base\":\"0000000000000000\",\"changes\":[{\"Nope\":1}]}\n",
    )
    .expect("seed");
    let back = TL.load(&b, None).expect("对不上的旧行被解了形状");
    assert_eq!(*back.book, *l.book);
    let fp = format!(
        "{:016x}",
        cmd_wire::fnv::fnv1a64(&std::fs::read(&b).expect("base"))
    );
    std::fs::write(
        &j,
        format!("{{\"base\":\"{fp}\",\"changes\":[{{\"Nope\":1}}]}}\n"),
    )
    .expect("seed");
    assert!(TL.load(&b, None).is_err(), "指纹对上、解不开的行没报读不懂");
    std::fs::remove_dir_all(&base).ok();
}

/// L9：日志里的改动正好抵消、此刻整份与盘上底本逐字节相同 ⇒ 不重写底本、只删日志（崩在当中旧行也不会再认一遍）。
#[test]
fn l9_replacing_with_the_same_bytes_only_drops_the_journal() {
    let base = test_home::scratch("l9");
    let (own, dir) = own_in(&base);
    let (b, j) = t_paths(&dir);
    let mut l = set(&own, &dir, None, "a", 1).0;
    let node = node_of(&b);
    l = set(&own, &dir, Some(&l), "a", 2).0;
    l = set(&own, &dir, Some(&l), "a", 1).0;
    assert!(j.exists());
    let held = own.lock(&dir).expect("lock");
    let (_, landed) = TL
        .replace(&own, &dir, &held, Tally::clone(&l.book))
        .expect("replace");
    assert_eq!(landed, Landed::default(), "同样的字节又写了一遍底本");
    assert!(!j.exists(), "日志没删");
    assert_eq!(node_of(&b), node);
    std::fs::remove_dir_all(&base).ok();
}

/// J2：加上这一行超过读上限 ⇒ 拒、一个字节不写（不然这一份从此读不出）。
#[test]
fn j2_a_record_past_the_cap_is_refused() {
    const SMALL: relay_route_core::Decl<relay_route_core::State> =
        relay_route_core::Decl::<relay_route_core::State>::foreign(
            ".cc-monitor/j/<sid>.jsonl",
            relay_route_core::Owner::Session,
            reject(20),
        );
    const JS: Journal = Journal::of(&SMALL);
    let base = test_home::scratch("j2");
    let (own, dir) = own_in(&base);
    let at = dir.join("s.jsonl").expect("at");
    let held = own.lock(&dir).expect("lock");
    JS.record(&own, &at, &held, b"{\"a\":1}").expect("first");
    JS.record(&own, &at, &held, b"{\"a\":2}").expect("second");
    assert!(
        JS.record(&own, &at, &held, b"{\"a\":3}").is_err(),
        "过了上限还追加"
    );
    assert_eq!(
        std::fs::read_to_string(at.as_path()).expect("read"),
        "{\"a\":1}\n{\"a\":2}\n"
    );
    std::fs::remove_dir_all(&base).ok();
}

/// J3：超读上限那一句三处同一句 —— 打开来读（`opened`）· 记一条（`record`）· 读日志新加那截（`tail`）
/// 各回「路径 ＋ 上限 ＋ 实际长度」那同一句。
#[test]
fn j3_over_the_cap_says_one_sentence_at_open_record_and_tail() {
    fn over(path: &Path, cap: u64, size: u64) -> String {
        copy_text(
            "reason.fs.readFailed",
            &[
                ("path", &path.display().to_string()),
                (
                    "why",
                    &copy_text(
                        "beFs.readRegularCapped.tooBigSized",
                        &[("cap", &cap.to_string()), ("size", &size.to_string())],
                    ),
                ),
            ],
        )
    }
    const SMALL_J: relay_route_core::Decl<relay_route_core::State> =
        relay_route_core::Decl::<relay_route_core::State>::foreign(
            ".cc-monitor/t.journal",
            relay_route_core::Owner::Machine,
            reject(20),
        );
    const LJ: Ledger<Tally> = Ledger::of(&T_BASE, &SMALL_J);
    const JS: Journal = Journal::of(&SMALL_J);
    let base = test_home::scratch("j3");
    let (own, dir) = own_in(&base);
    let held = own.lock(&dir).expect("lock");
    // 打开：状态那一行上限 16，盘上 17 字节。
    let p = base.join("x.json");
    std::fs::write(&p, vec![b' '; 17]).expect("seed");
    let Read::Unreadable(s) = STATE.read_stream(&p, stream_json) else {
        panic!("打开：超上限没答读不出");
    };
    assert_eq!(s.said, over(&p, 16, 17), "打开那一处另说一句");
    // 记一条：已有 16 字节，再加 8 字节一行 ⇒ 24 > 20。
    let at = dir.join("s.jsonl").expect("at");
    JS.record(&own, &at, &held, b"{\"a\":1}").expect("first");
    JS.record(&own, &at, &held, b"{\"a\":2}").expect("second");
    let Err(s) = JS.record(&own, &at, &held, b"{\"a\":3}") else {
        panic!("记一条：过了上限还追加");
    };
    assert_eq!(s.said, over(at.as_path(), 20, 24), "记一条那一处另说一句");
    // 读日志新加那截：底本在、日志 21 字节 ⇒ 超上限。
    let b = dir.as_path().join("t.json");
    LJ.replace(&own, &dir, &held, Tally::default())
        .expect("seed base");
    let j = LJ.journal_of(&b);
    std::fs::write(&j, vec![b'x'; 21]).expect("seed journal");
    let Err(s) = LJ.load(&b, None) else {
        panic!("读日志：超上限还读进来了");
    };
    assert_eq!(s.said, over(&j, 20, 21), "读日志那一处另说一句");
    drop(held);
    std::fs::remove_dir_all(&base).ok();
}

/// L10：压实线不高过日志的读上限 —— 日志上限比底本一半小时，攒到日志上限就压实，不撞上限、不报错。
#[test]
fn l10_the_compaction_line_never_passes_the_journal_cap() {
    const SMALL_J: relay_route_core::Decl<relay_route_core::State> =
        relay_route_core::Decl::<relay_route_core::State>::foreign(
            ".cc-monitor/t.journal",
            relay_route_core::Owner::Machine,
            reject(256),
        );
    const LJ: Ledger<Tally> = Ledger::of(&T_BASE, &SMALL_J);
    let base = test_home::scratch("l10");
    let (own, dir) = own_in(&base);
    let (_, j) = t_paths(&dir);
    let held = own.lock(&dir).expect("lock");
    let seed = Tally {
        pad: "x".repeat(8 << 10),
        ..Tally::default()
    };
    let (mut l, _) = LJ.replace(&own, &dir, &held, seed).expect("seed");
    let mut compacted = 0;
    for i in 0..20u64 {
        let ((), next, w) = LJ
            .change(&own, &dir, &held, Some(&l), |_| {
                ((), vec![Bump::Set(format!("k{i:03}"), i)])
            })
            .expect("撞上日志上限报错了");
        compacted += u64::from(w.rewrote > 0);
        assert!(len_of(&j) <= 256, "日志超过上限");
        l = next;
    }
    assert!(compacted > 0, "一次都没压实");
    assert_eq!(
        LJ.load(&dir.as_path().join("t.json"), None)
            .expect("load")
            .book
            .n
            .len(),
        20
    );
    std::fs::remove_dir_all(&base).ok();
}

/// L11：散行（`stray`）：指纹对不上此刻底本的行依次交回改动；读不懂的行跳过；对得上的行不交；只读、一个字节不写。
#[test]
fn l11_stray_hands_back_only_lines_that_miss_the_base() {
    let base = test_home::scratch("l11");
    let (own, dir) = own_in(&base);
    let (b, j) = t_paths(&dir);
    let l = set(&own, &dir, None, "a", 1).0;
    set(&own, &dir, Some(&l), "b", 2);
    assert!(TL.stray(&b).is_empty(), "对得上的行也交回了");
    // 不认日志的旧后端整份换了底本；日志里再垫一行读不懂的。
    std::fs::write(
        &b,
        b"{\"version\":1,\"pad\":\"\",\"n\":{\"a\":1,\"c\":3}}\n",
    )
    .expect("swap");
    {
        use std::io::Write as _;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&j)
            .expect("open");
        f.write_all(b"not json\n").expect("bad line");
    }
    let (base_bytes, journal) = (
        std::fs::read(&b).expect("base"),
        std::fs::read(&j).expect("journal"),
    );
    let got: Vec<(String, u64)> = TL
        .stray(&b)
        .into_iter()
        .map(|c| match c {
            Bump::Set(k, v) => (k, v),
        })
        .collect();
    assert_eq!(got, vec![("b".to_string(), 2)], "散行交回的不对");
    assert_eq!(
        std::fs::read(&b).expect("base"),
        base_bytes,
        "读散行动了底本"
    );
    assert_eq!(
        std::fs::read(&j).expect("journal"),
        journal,
        "读散行动了日志"
    );
    std::fs::remove_dir_all(&base).ok();
}

/// 收散行的那一形：同 [`Tally`]，压实前把散行里底本没有的键补回。
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
struct Mend {
    #[serde(default)]
    pad: String,
    #[serde(default)]
    n: std::collections::BTreeMap<String, u64>,
}

impl Fold for Mend {
    type Change = Bump;
    fn apply(&mut self, c: Bump) {
        match c {
            Bump::Set(k, v) => {
                self.n.insert(k, v);
            }
        }
    }
    fn take_stray(&mut self, stray: Vec<Bump>) {
        for Bump::Set(k, v) in stray {
            self.n.entry(k).or_insert(v);
        }
    }
}

const ML: Ledger<Mend> = Ledger::of(&T_BASE, &T_JOURNAL);

/// L12：压实前收散行：有散行 ⇒ `replace` 写之前交给 `Fold` 的那一口（照它补回的写进底本、删日志）；
/// 那一口是缺省（什么都不做）⇒ 底本照交来的那一份，与没有这口子时一样。
#[test]
fn l12_compaction_hands_stray_lines_to_the_fold_first() {
    let swapped = b"{\"version\":1,\"pad\":\"\",\"n\":{\"a\":1,\"c\":3}}\n";
    // 收散行的那一形：散行里的 b 补回，底本里已有的不改。
    let base = test_home::scratch("l12m");
    let (own, dir) = own_in(&base);
    let (b, j) = t_paths(&dir);
    let held = own.lock(&dir).expect("lock");
    let set_m = |k: &str, v: u64, prev: Option<&Loaded<Mend>>| {
        ML.change(&own, &dir, &held, prev, |_| {
            ((), vec![Bump::Set(k.into(), v)])
        })
        .expect("change")
        .1
    };
    let l = set_m("a", 1, None);
    set_m("b", 2, Some(&l));
    std::fs::write(&b, swapped).expect("swap");
    let cur = ML.load(&b, None).expect("load");
    assert_eq!(cur.book.n.get("b"), None, "散行被当成对得上的读进来了");
    let (now, _) = ML
        .replace(&own, &dir, &held, Mend::clone(&cur.book))
        .expect("replace");
    assert_eq!(now.book.n.get("b"), Some(&2), "压实丢了散行");
    assert_eq!(now.book.n.get("c"), Some(&3), "底本里的丢了");
    assert!(!j.exists(), "压实之后日志还在");
    assert_eq!(
        *ML.load(&b, None).expect("load").book,
        *now.book,
        "盘上与回的那一份不同"
    );
    drop(held);
    std::fs::remove_dir_all(&base).ok();
    // 缺省那一口：底本照交来的那一份写，散行不进来。
    let base = test_home::scratch("l12t");
    let (own, dir) = own_in(&base);
    let (b, j) = t_paths(&dir);
    let l = set(&own, &dir, None, "a", 1).0;
    set(&own, &dir, Some(&l), "b", 2);
    std::fs::write(&b, swapped).expect("swap");
    let cur = TL.load(&b, None).expect("load");
    let held = own.lock(&dir).expect("lock");
    let (now, _) = TL
        .replace(&own, &dir, &held, Tally::clone(&cur.book))
        .expect("replace");
    drop(held);
    assert_eq!(*now.book, *cur.book, "缺省那一口改了交来的那一份");
    assert!(!j.exists());
    std::fs::remove_dir_all(&base).ok();
}

// ── 缓存口 · 账本退出压实 ────────────────────────────────────────────────────

/// 判据用的一行缓存：去抖 1 秒（判据给此刻，不拿墙钟）。
const C_DECL: relay_route_core::Decl<relay_route_core::Cache> =
    relay_route_core::Decl::<relay_route_core::Cache>::json(
        ".cc-monitor/c/x.json",
        3,
        skip(1 << 20),
    )
    .debounced(1_000);
const C: Cached<serde_json::Value> = Cached::of(&C_DECL);

/// ★ 缓存口：开着写回器、窗口里改 N 次 ⇒ 盘上落 1 次；冲刷后是最后那一份、带版本；读回照声明（读三态同 `Doc`）。
#[test]
fn c1_cached_lands_once_per_window_and_flush_lands_the_last() {
    let base = test_home::scratch("c1");
    let (own, dir) = own_in(&base);
    own.arm_write_back();
    let file = dir.join("x.json").expect("file");
    let mem = std::sync::Arc::new(std::sync::Mutex::new(serde_json::json!({"n": 0})));
    let mut writes = 0;
    for i in 0..8u64 {
        *mem.lock().unwrap() = serde_json::json!({ "n": i });
        let (m, p) = (std::sync::Arc::clone(&mem), file.as_path().to_path_buf());
        let wrote = C.mark_dirty_at(&own, std::slice::from_ref(&dir), &file, 10 + i, move || {
            C.body(&p, &m.lock().unwrap()).ok()
        });
        writes += u32::from(wrote.is_some());
    }
    assert_eq!(writes, 1, "窗口里改 8 次该只落 1 次");
    assert_eq!(own.flush_write_back(), 1);
    let back: serde_json::Value =
        serde_json::from_slice(&std::fs::read(file.as_path()).unwrap()).unwrap();
    assert_eq!(back, serde_json::json!({"n": 7, "version": 3}));
    match C.doc.read(file.as_path()) {
        Read::Present(v) => assert_eq!(v, serde_json::json!({"n": 7})),
        other => panic!("读不回：{other:?}"),
    }
    std::fs::remove_dir_all(&base).ok();
}

/// ★ 账本：开着写回器追加 N 行 ⇒ 冲刷后日志不在、底本读回与压前一样；没开 ⇒ 日志留着、不登记压实。
#[test]
fn c2_an_armed_ledger_is_compacted_at_exit() {
    let base = test_home::scratch("c2");
    let (own, dir) = own_in(&base);
    let (b, j) = t_paths(&dir);
    let mut l = set(&own, &dir, None, "a", 1).0;
    l = set(&own, &dir, Some(&l), "b", 2).0;
    assert_eq!(own.flush_write_back(), 0);
    assert!(j.exists(), "没开写回器也压了");
    own.arm_write_back();
    for i in 0..4u64 {
        l = set(&own, &dir, Some(&l), &format!("k{i}"), i).0;
    }
    assert!(j.exists(), "追加那一下就压了");
    own.flush_write_back();
    assert!(!j.exists(), "退出冲刷没压实：日志还在");
    let back = TL.load(&b, None).expect("load");
    assert_eq!(*back.book, *l.book, "压实之后读回的与压前不同");
    std::fs::remove_dir_all(&base).ok();
}

/// ★ 缓存经 `Doc::write` 写也不留旁名（不落盘那一档照样原子换）。
#[test]
fn c3_a_cache_written_through_doc_leaves_no_side_file() {
    let base = test_home::scratch("c3");
    let (own, dir) = own_in(&base);
    let held = own.lock(&dir).expect("lock");
    C.doc
        .write_named(&own, &dir, "x.json", &held, &serde_json::json!({"a": 1}))
        .expect("write");
    assert_eq!(guard_core::files_under(dir.as_path()), ["x.json"]);
    std::fs::remove_dir_all(&base).ok();
}
