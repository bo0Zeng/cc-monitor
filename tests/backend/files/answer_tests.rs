//! `files-read` 这一族的判据：经唯一入口 [`answer`] 按能力名问每一条，钉它们真答出来的东西（入参真被读 · 码不是鬼影 · 回包等于常量 · 路径一路无损）。

use super::*;

use crate::files::index::test_support::resident_lock;

use cmd_wire::files as w;
// 按能力名问的那一口住 `files::test_support`（上层的判据也用）。
use crate::files::test_support::{answer, answer_wire, CAPABILITIES};

/// 那条能力的入参类型认得的键：喂一个不认得的键，解码器拒的原话（诊断）里列着它认得的全部字段（从类型来，不另抄一份）。
fn req_fields(cap: &str) -> std::collections::BTreeSet<String> {
    let said = match answer(
        cap,
        &serde_json::json!({ "__probe__": 1 }),
        &Default::default(),
    ) {
        Err(s) if s.code.as_deref() == Some("bad_args") => s.raw.unwrap_or_default(),
        other => panic!("`{cap}` 收下了一个不认得的键：{other:?}"),
    };
    if said.contains("there are no fields") {
        return Default::default();
    }
    let tail = said
        .split("expected")
        .nth(1)
        .unwrap_or_else(|| panic!("认不出那一句：{said}"));
    tail.split('`')
        .skip(1)
        .step_by(2)
        .map(str::to_string)
        .collect()
}

/// 同住 `files/` 的写面那几份（相对 `files/`）：不是读族，下面那几条读族判据不扫它们。
const WRITE_FACE: &[&str] = &[
    "batch.rs",
    "commit.rs",
    "commit/session_attachment.rs",
    "extract.rs",
    "upload_chunks.rs",
    "write.rs",
];

/// 读族的 `(文件名, 整份源码)`：`files/` 底下摘掉 [`WRITE_FACE`]。
///
/// 走 `guard_core::scan_tree!`。
///
/// ⚠ 宏自称按 `file!()` 摘除调用者自己那一份，**在这里不生效**：判据由 `#[path]` 挂载之后 `file!()`
/// 是折返路径 ⇒ 后缀比不命中。承重的是住址：本文件住 `tests/backend/files/`、
/// **根本不在被扫的那棵树里**。
fn family_sources() -> Vec<(String, String)> {
    let dir = guard_core::addr::backend_src_root().join("files");
    let rel_of = |p: &std::path::Path| {
        p.strip_prefix(&dir)
            .unwrap_or(p)
            .to_string_lossy()
            .replace('\\', "/")
    };
    let all = guard_core::scan_tree!(&dir, &["rs"]);
    // 摘掉的那几份都得真在：改了名却没跟上这张表 ⇒ 写面那一份会悄悄混进读族的人群。
    for w in WRITE_FACE {
        assert!(
            all.iter().any(|(p, _)| rel_of(p) == *w),
            "`files/{w}` 不在了 —— 写面那张摘除表没跟上"
        );
    }
    let mut out: Vec<(String, String)> = all
        .into_iter()
        .filter(|(p, _)| !WRITE_FACE.contains(&rel_of(p).as_str()))
        .map(|(p, src)| {
            (
                p.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or_default()
                    .to_string(),
                src,
            )
        })
        .collect();
    out.sort();
    // ★ 反空真：扫不到东西时下面每一条都会「对空集全称成立」，恒绿。
    assert!(
        out.len() >= 4,
        "本族目录下只扫到 {} 份 `.rs` —— 采集坏了（落地时是 4 份：\
         mod / index / raw / browse_watch）。\n\
         🔴 「扫不到」与「都干净」在断言上一模一样，所以这一条必须在。",
        out.len()
    );
    let bytes: usize = out.iter().map(|(_, s)| s.len()).sum();
    assert!(
        bytes >= 20_000,
        "本族源码只扫到 {bytes} 字节 —— 采集到的不是真代码"
    );
    out
}

/// `files.index.rebuild` 的「条目数」钉成一条**相等**断言（夹具按构造知道自己有多少条）。回包的键由类型管。
#[test]
fn the_index_rebuild_counts_what_the_fixture_really_has() {
    let _lock = resident_lock();
    // 🔴 这个位是**进程级**的，而 `cargo test` 默认并行 ⇒ 先串行（理由住 `index_testing.rs`）
    let _serial = crate::files::index::test_support::serial();
    let fx = crate::files::index::tests::make_tree("rebuild-fields", 2, 3, 0);
    let v = answer(
        "files.index.rebuild",
        &serde_json::json!({"path": fx.root.to_str().expect("夹具路径是 ASCII")}),
        &Default::default(),
    )
    .expect("rebuild 不该失败");
    // ★ 主锚是**相等**，不是「> 0」：地板在「少走了一半」这个方向上是瞎的。
    assert_eq!(
        v.get("entries").and_then(serde_json::Value::as_u64),
        Some(fx.entries as u64),
        "走出来的条目数与夹具**按构造**造的条数不等 —— 那一趟没走完整棵树"
    );
    // ★ 而且它真的把常驻那一份换上去了（不然这条命令只是个回参好看的空转）。
    assert_eq!(
        index::status().entries,
        fx.entries,
        "`rebuild` 回参说走了这么多条，而常驻那一份不是这个数 —— 它没换上去"
    );
}

/// 🔴🔴 **根读不进去 ⇒ 拒，而且常驻那一份一个字节不动。**
///
/// # 它治的那一形（现打逼出来的，不是假想）
///
/// `index::build` 对一个打不开的根**不会失败**：只把 `unreadable_dirs` 加一，
/// 然后交一份**空快照**；而 `index::rebuild_once` 会把常驻那一份**整份换掉**。
/// ⇒ 调用方路径打错一个字母，手上那份好索引就被一份空的顶掉，
/// 而回参看起来像成功（`entries: 0` 与「这台机器上真的没文件」同形）。
///
/// ⇒ 主锚写成**相等**：被拒之前的条目数 == 被拒之后的条目数。
/// 「回了个错」这一半是必要不充分的 —— 回错的同时把索引清了，本仓就又多一次静默缩水。
#[test]
fn a_rebuild_on_an_unreadable_root_is_refused_without_touching_the_resident_index() {
    let _lock = resident_lock();
    // 🔴 这个位是**进程级**的，而 `cargo test` 默认并行 ⇒ 先串行（理由住 `index_testing.rs`）
    let _serial = crate::files::index::test_support::serial();
    let fx = crate::files::index::tests::make_tree("rebuild-keep", 2, 2, 0);
    answer(
        "files.index.rebuild",
        &serde_json::json!({"path": fx.root.to_str().expect("夹具路径是 ASCII")}),
        &Default::default(),
    )
    .expect("先建一份好的");
    let before = index::status().entries;
    assert_eq!(before, fx.entries, "起跑状态就不对，下面那条比不了");

    let nowhere = std::env::temp_dir().join(format!("ccm-24f-noroot-{}", std::process::id()));
    std::fs::remove_dir_all(&nowhere).ok();
    let got = answer(
        "files.index.rebuild",
        &serde_json::json!({"path": nowhere.to_str().expect("ASCII")}),
        &Default::default(),
    );
    assert!(
        matches!(
            &got,
            Err(s) if s.code.as_deref() == Some("unreadable")
        ),
        "对一个打不开的根没有回 `unreadable`，回的是 {got:?}"
    );
    assert_eq!(
        index::status().entries,
        before,
        "🔴 被拒的那一趟把常驻索引换掉了 —— 一次打错的路径不许把好索引清成空的"
    );
}

/// `files.browse` 的差分算对了（回包的键由类型管）。
///
/// ⚠ 顺手钉住**空数组是合法的**那一格：它的语义是「现在什么都没在看」⇒ 全卸。
/// 「少了 `dirs`」是另一件事（`bad_args`），由下面那条错误码判据行使。
#[test]
fn the_browse_diff_counts_are_exact() {
    let _lock = resident_lock();
    let fx = crate::files::index::tests::make_tree("browse-fields", 2, 1, 0);
    let one = fx.root.join("d0000");
    let v = answer(
        "files.browse",
        &serde_json::json!({"dirs": [one.to_str().expect("夹具路径是 ASCII")]}),
        &Default::default(),
    )
    .expect("browse 不该失败");
    // ★ 相等断言，不是地板：一个目录进去 ⇒ 挂上 1 个、卸掉 0 个、拒掉 0 个。
    assert_eq!(
        (
            v.get("added").and_then(serde_json::Value::as_u64),
            v.get("removed").and_then(serde_json::Value::as_u64),
            v.get("rejected").and_then(serde_json::Value::as_u64),
        ),
        (Some(1), Some(0), Some(0)),
        "一个目录的那一趟差分算错了"
    );
    assert_eq!(
        v.get("browse_watch_cap")
            .and_then(serde_json::Value::as_u64),
        Some(crate::files::browse_watch::MAX_BROWSE_WATCHES as u64),
        "回参里那个上限不是后端真用的那个 —— 调用方按它决定该少送几个"
    );
    // ★ 空数组：**全卸**，而且它不是「少了 `dirs`」。
    let v2 = answer(
        "files.browse",
        &serde_json::json!({"dirs": []}),
        &Default::default(),
    )
    .expect("空数组是合法的");
    assert_eq!(
        (
            v2.get("added").and_then(serde_json::Value::as_u64),
            v2.get("removed").and_then(serde_json::Value::as_u64),
        ),
        (Some(0), Some(1)),
        "空数组没有把上一趟那一个卸掉 —— 那 watch 会一直留着，而用户已经不看它了"
    );
}

/// 🔴🔴 **`args` 那一侧终于也去对真解析器了**〔`24f` 第三刀补， 登记的那条欠账〕。
///
/// # 它补的是哪一格
///
/// 出方向那一侧早就有实打对拍（[`the_index_rebuild_counts_what_the_fixture_really_has`]
/// 那几条；回包的键今天由两端共用的类型管）。
/// 而**入方向的 `args` 从来没有任何东西拿它去对真解析器** ——
/// 登记过这条欠账，而且它已经出过一次事：
/// `files.ls` 的 `args` 里写着 `ignore_ascii_case`，**而 `answer_ls` 一次都没读它**
///（从 `files.find` 抄过来的鬼影，`24f` 第二刀现打逮到、已摘）。
///
/// 🔴 **这比「少声明一个参数」更坏**：`src/doc/IPC-PROTOCOL.md §10` 是**冻结的线上契约**、
/// 读者在仓外，一个「写了也不起作用」的参数就是在那份文档里**撒谎** ——
/// 而调用方发了它、以为生效了，行为却一个字没变。
///
/// # 怎么判：**差分**，不是「名字出现在源码里」
///
/// 「`answer_ls` 里有没有 `ignore_ascii_case` 这个串」是**源码扫描**，
/// 而那个鬼影恰恰是**被声明、没被读** —— 扫描在它身上是瞎的（表自己就在被扫的树里）。
/// ⇒ 本条判的是**行为**：每个声明的参数都配一对只差**那一个键**的入参，
/// 两趟**真的调进去**，答案必须**不同**。答案相同 = 这个参数没被读 = 声明在撒谎。
///
/// 三条各自独立，缺一条本条就会退化：
/// ① **分区恒等** —— 探针表里每条能力的参数集 **==** 它 `args` 声明的那一套（**两向**）。
///    ⇒ 往声明里加一个参数而不写探针，当场红（那正是鬼影混进来的路）。
/// ② **一次只差一个键** —— 两份入参的键集对称差必须**恰好**是被测的那个参数。
///    ⇒ 不许拿「顺手把 path 也换了」的两趟去冒充「limit 被读了」。
/// ③ **阴性对照** —— 喂一个**没声明**的参数进去，答案必须**相同**。
///    没有它，一把「什么都说不同」的坏尺子照样全绿。这一格用的正是当年那个鬼影
///    （`files.ls` + `ignore_ascii_case`），它今天必须**不起作用**。
///
/// # ⚠ 它买不到什么（如实登记）
///
/// - 只买「**这个参数被读了**」，**不买**「读得对」：语义对不对仍然是各条命令自己的判据。
/// - 只覆盖**今天造得出差分**的参数。将来若有一个参数在任何输入下都不改变可观测答案
///   （纯旁路的开关），本条写不出探针 ⇒ 分区恒等会逼那个人在这里**当面交代**，
///   而不是让它静默进契约文档。**那是刻意的。**
#[test]
fn every_declared_arg_is_really_read_by_the_parser() {
    let _lock = resident_lock();

    // 语料：一棵合成树 ＋ 它的一个子目录（数据源纪律 —— 全合成，不碰真目录）。
    let fx = crate::files::index::tests::make_tree("args-probe", 3, 4, 0);
    let sub = fx.root.join("d0000");
    let p = |x: &std::path::Path| {
        serde_json::Value::String(x.to_str().expect("夹具路径是 ASCII").to_string())
    };

    // `files.find` 那几条要有一份**真的**常驻索引才谈得上差分。
    // 🔴 这个位是**进程级**的，而 `cargo test` 默认并行 ⇒ 先串行（理由住 `index_testing.rs`）
    let _serial = crate::files::index::test_support::serial();
    crate::files::index::rebuild_once(&fx.root).expect("本格独占跑，抢不到就是并发保护写错了");

    // `files.read.text` 的两份夹具 —— 放在那棵树**之外**（免得动了树的形状）。
    let text_dir = std::env::temp_dir().join(format!("ccm-f7a-args-{}", std::process::id()));
    std::fs::create_dir_all(&text_dir).expect("建夹具目录");
    let text_a = text_dir.join("a.txt");
    let text_b = text_dir.join("b.txt");
    std::fs::write(&text_a, b"alpha\n").expect("铺 a");
    std::fs::write(&text_b, b"beta\n").expect("铺 b");

    // `seq` / `stream` 那两条要一个先来过更大号的搜索框。
    for st in ["probe-seq", "probe-stream-a"] {
        crate::files::index::ticket(st, 9).expect("登记一个先来的号");
    }
    // `files.menu` 那几对：选中的一行文件（`files-ls` 回包里那一形）· 那台连着 / 断着。
    let at = w::WirePath(b"/srv/data/a.txt".to_vec());
    let menu_row = serde_json::to_value(w::LsEntry {
        path: at.clone(),
        name: w::WirePath(b"a.txt".to_vec()),
        kind: w::FileKind::File,
        size: Some(3),
        size_text: None,
        mtime_secs: None,
        mtime_text: None,
        mtime_full: None,
        link_dir: None,
        link_to: None,
        class: w::FileClass::Text,
        type_text: String::new(),
        gates: None,
        shown: at,
        hidden: false,
    })
    .expect("一行写成 JSON");
    let here_on = serde_json::to_value(w::Here::default()).expect("连着那一形");
    let here_cut = serde_json::to_value(w::Here {
        offline: Some(w::Cut::Machine),
        unavailable: Vec::new(),
    })
    .expect("断着那一形");
    // `files.ls` 的 `after` 那一对：子目录排好的第一项的键。
    let first_of_sub = answer(
        "files.ls",
        &serde_json::json!({ "path": p(&sub) }),
        &Default::default(),
    )
    .expect("列子目录")["order"][0]
        .clone();
    // 🔴 探针表：`(能力, 被测参数, 甲, 乙)` —— 甲乙只差那一个键，答案必须不同。
    //   ⚠ 顺序承重：`files.browse` 会往 overlay 里加东西、`files.index.rebuild` 会把
    //   常驻那一份整份换掉 ⇒ 两者都排在 `files.find` 之后，免得前一条把后一条的地基抽了。
    let probes: Vec<(&str, &str, serde_json::Value, serde_json::Value)> = vec![
        // `files.size` 的 `path`：整棵 vs 其中一个子目录，数必然不同。
        (
            "files.size",
            "path",
            serde_json::json!({ "path": p(&fx.root) }),
            serde_json::json!({ "path": p(&sub) }),
        ),
        (
            "files.ls",
            "path",
            serde_json::json!({ "path": p(&fx.root) }),
            serde_json::json!({ "path": p(&sub) }),
        ),
        (
            "files.ls",
            "limit",
            serde_json::json!({ "path": p(&fx.root), "limit": 1000 }),
            serde_json::json!({ "path": p(&fx.root), "limit": 1 }),
        ),
        // 只列文件夹：根底下有文件也有目录 ⇒ 列出来的必然不同。
        (
            "files.ls",
            "dirs_only",
            serde_json::json!({ "path": p(&sub), "dirs_only": false }),
            serde_json::json!({ "path": p(&sub), "dirs_only": true }),
        ),
        // 记号：带上一次的记号再问 ⇒ 没变（整份 vs `same`）。
        (
            "files.ls",
            "held",
            serde_json::json!({ "path": p(&sub) }),
            serde_json::json!({ "path": p(&sub), "held": held_of(&sub) }),
        ),
        // 一窗：只要第一项 ⇒ 少了后面那几项。
        (
            "files.ls",
            "range",
            serde_json::json!({ "path": p(&sub) }),
            serde_json::json!({ "path": p(&sub), "range": {"from": 0, "limit": 1} }),
        ),
        // 续页：从排好的第一项之后起 ⇒ 少了第一项。
        (
            "files.ls",
            "after",
            serde_json::json!({ "path": p(&sub) }),
            serde_json::json!({ "path": p(&sub), "after": first_of_sub.clone() }),
        ),
        // 排序：同一个目录正着排与反着排，那一屏的先后必然不同。
        (
            "files.ls",
            "sort",
            serde_json::json!({ "path": p(&sub), "sort": {"by": "name"} }),
            serde_json::json!({ "path": p(&sub), "sort": {"by": "name", "reverse": true} }),
        ),
        (
            "files.stat",
            "path",
            serde_json::json!({ "path": p(&fx.root) }),
            serde_json::json!({ "path": p(&sub) }),
        ),
        // `files.find`：两侧都给 `under`（不给 ⇒ 家目录，而夹具不在家目录里）。
        (
            "files.find",
            "query",
            serde_json::json!({ "under": p(&fx.root), "query": "f0000" }),
            serde_json::json!({ "under": p(&fx.root), "query": "d0000" }),
        ),
        (
            "files.find",
            "under",
            serde_json::json!({ "under": p(&fx.root), "query": "f0000" }),
            serde_json::json!({ "under": p(&sub), "query": "f0000" }),
        ),
        (
            "files.find",
            "limit",
            serde_json::json!({ "under": p(&fx.root), "query": "f0000", "limit": 1000 }),
            serde_json::json!({ "under": p(&fx.root), "query": "f0000", "limit": 1 }),
        ),
        (
            "files.find",
            "sort",
            serde_json::json!({ "under": p(&fx.root), "query": "", "sort": "relevance" }),
            serde_json::json!({ "under": p(&fx.root), "query": "", "sort": "name" }),
        ),
        (
            "files.find",
            "desc",
            serde_json::json!({ "under": p(&fx.root), "query": "f0000", "desc": false }),
            serde_json::json!({ "under": p(&fx.root), "query": "f0000", "desc": true }),
        ),
        (
            "files.find",
            "scope",
            serde_json::json!({ "under": p(&fx.root), "query": "f0000", "scope": "under" }),
            serde_json::json!({ "under": p(&fx.root), "query": "f0000", "scope": "machine" }),
        ),
        (
            "files.find",
            "offset",
            serde_json::json!({ "under": p(&fx.root), "query": "f0000", "offset": 0 }),
            serde_json::json!({ "under": p(&fx.root), "query": "f0000", "offset": 1 }),
        ),
        // 号：这个搜索框先来过 9 ⇒ 1 被丢、10 照常。
        (
            "files.find",
            "seq",
            serde_json::json!({ "under": p(&fx.root), "query": "f0000", "stream": "probe-seq", "seq": 1 }),
            serde_json::json!({ "under": p(&fx.root), "query": "f0000", "stream": "probe-seq", "seq": 10 }),
        ),
        // 搜索框：甲那个先来过 9 ⇒ 号 1 被丢；乙那个是新的 ⇒ 照常。
        (
            "files.find",
            "stream",
            serde_json::json!({ "under": p(&fx.root), "query": "f0000", "stream": "probe-stream-a", "seq": 1 }),
            serde_json::json!({ "under": p(&fx.root), "query": "f0000", "stream": "probe-stream-b", "seq": 1 }),
        ),
        (
            "files.browse",
            "dirs",
            serde_json::json!({ "dirs": [] }),
            serde_json::json!({ "dirs": [p(&sub)] }),
        ),
        (
            "files.index.rebuild",
            "path",
            serde_json::json!({ "path": p(&fx.root) }),
            serde_json::json!({ "path": p(&sub) }),
        ),
        // 折不折大小写：同一块盘上的目录答得一样，空路径拒 ⇒ 这一对证得了 `path` 被读了。
        (
            "files.case",
            "path",
            serde_json::json!({ "path": p(&fx.root) }),
            serde_json::json!({ "path": "" }),
        ),
        // 同族第七条：两份不同内容的文本 · 同一份在两个上限下（一个放得下、一个放不下）。
        (
            "files.read.text",
            "path",
            serde_json::json!({ "path": p(&text_a), "max_bytes": 1000 }),
            serde_json::json!({ "path": p(&text_b), "max_bytes": 1000 }),
        ),
        (
            "files.read.text",
            "max_bytes",
            serde_json::json!({ "path": p(&text_a), "max_bytes": 1000 }),
            serde_json::json!({ "path": p(&text_a), "max_bytes": 1 }),
        ),
        // `files.read.chunk` 的三个参数：各差一个键，读回的字节必然不同。
        (
            "files.read.chunk",
            "path",
            serde_json::json!({ "path": p(&text_a), "offset": 0, "len": 4 }),
            serde_json::json!({ "path": p(&text_b), "offset": 0, "len": 4 }),
        ),
        (
            "files.read.chunk",
            "offset",
            serde_json::json!({ "path": p(&text_a), "offset": 0, "len": 4 }),
            serde_json::json!({ "path": p(&text_a), "offset": 1, "len": 4 }),
        ),
        (
            "files.read.chunk",
            "len",
            serde_json::json!({ "path": p(&text_a), "offset": 0, "len": 4 }),
            // 读回的那一块是应答后面跟着的原样体、不进 JSON：`len` 读没读，看它读到头没有（`eof`）。
            serde_json::json!({ "path": p(&text_a), "offset": 0, "len": 64 }),
        ),
        // `files.grep` 的四个参数：那两份文本（`alpha` / `beta`）所在的目录上各差一个键，命中必然不同。
        (
            "files.grep",
            "path",
            serde_json::json!({ "path": p(&text_dir), "needle": "alpha" }),
            serde_json::json!({ "path": p(&fx.root), "needle": "alpha" }),
        ),
        (
            "files.grep",
            "needle",
            serde_json::json!({ "path": p(&text_dir), "needle": "alpha" }),
            serde_json::json!({ "path": p(&text_dir), "needle": "beta" }),
        ),
        (
            "files.grep",
            "ignore_ascii_case",
            serde_json::json!({ "path": p(&text_dir), "needle": "ALPHA", "ignore_ascii_case": true }),
            serde_json::json!({ "path": p(&text_dir), "needle": "ALPHA", "ignore_ascii_case": false }),
        ),
        (
            "files.grep",
            "limit",
            serde_json::json!({ "path": p(&text_dir), "needle": "a", "limit": 1000 }),
            serde_json::json!({ "path": p(&text_dir), "needle": "a", "limit": 1 }),
        ),
        // `files.menu` 的四个参数：选中空着 vs 一行文件 · 连着 vs 那台断着 · 不归计划 vs 归「T」那一格 · 不带权限位 vs 带，菜单成品必然不同。
        (
            "files.menu",
            "picked",
            serde_json::json!({ "picked": [], "here": here_on, "plan": null }),
            serde_json::json!({ "picked": [menu_row.clone()], "here": here_on, "plan": null }),
        ),
        (
            "files.menu",
            "here",
            serde_json::json!({ "picked": [menu_row.clone()], "here": here_on, "plan": null }),
            serde_json::json!({ "picked": [menu_row.clone()], "here": here_cut, "plan": null }),
        ),
        (
            "files.menu",
            "plan",
            serde_json::json!({ "picked": [menu_row.clone()], "here": here_on, "plan": null }),
            serde_json::json!({ "picked": [menu_row.clone()], "here": here_on, "plan": "T" }),
        ),
        (
            "files.menu",
            "modes",
            serde_json::json!({ "picked": [menu_row.clone()], "here": here_on, "plan": null }),
            serde_json::json!({ "picked": [menu_row.clone()], "here": here_on, "plan": null, "modes": [420] }),
        ),
    ];

    // ── ① 分区恒等：探针表 ↔ `args` 声明，逐条能力**两向相等** ─────────────
    for &cap in CAPABILITIES {
        let probed: std::collections::BTreeSet<&str> = probes
            .iter()
            .filter(|(c, ..)| *c == cap)
            .map(|(_, a, ..)| *a)
            .collect();
        let declared = req_fields(cap);
        let declared: std::collections::BTreeSet<&str> =
            declared.iter().map(String::as_str).collect();
        assert_eq!(
            probed, declared,
            "\n能力 `{}` 的**入参探针**与它声明的 `args` 对不上。\n\
             声明里有而探针没有 ⇒ 🔴 那个参数**没有任何东西证明它真被读了** —— \n\
             `files.ls` 的 `ignore_ascii_case` 当年就是这么在契约文档里躺了一版。\n\
             探针有而声明没有 ⇒ 探针表腐了（登记表腐烂比没有登记更糟）。",
            cap
        );
    }

    // ── ② 逐条：只差一个键 · 答案必须不同 ──────────────────────────────────
    let keys = |v: &serde_json::Value| -> std::collections::BTreeSet<String> {
        v.as_object()
            .expect("入参该是一个对象")
            .keys()
            .cloned()
            .collect()
    };
    let mut checked = 0usize;
    for (cap, arg, a, b) in &probes {
        let (ka, kb) = (keys(a), keys(b));
        let diff: Vec<&String> = ka.symmetric_difference(&kb).collect();
        assert!(
            ka == kb || (diff.len() == 1 && diff[0] == arg),
            "`{cap}` / `{arg}` 那一对入参差的不止那一个键：{diff:?}\n\
             ⇒ 答案不同可能是**别的键**造成的，这一对证不了 `{arg}` 被读了"
        );
        let ra = format!("{:?}", answer(cap, a, &Default::default()).map(steady));
        let rb = format!("{:?}", answer(cap, b, &Default::default()).map(steady));
        assert_ne!(
            ra, rb,
            "\n🔴 `{cap}` 的参数 `{arg}` **改了也不起作用** —— 两趟只差这一个键，答案却一模一样。\n\
             那就是「声明了、解析器没读」，而 `src/doc/IPC-PROTOCOL.md §10` 是**冻结的\n\
             线上契约**、读者在仓外 ⇒ 这一条等于在那份文档里撒谎。\n\
             两条出路：把它真读起来，或者把它从 `args` 与 `§10` 里一起摘掉\n\
             （`files.ls` 的 `ignore_ascii_case` 走的是后一条）。"
        );
        checked += 1;
    }
    // 探针对数恒等：8 → 10（`files.read.text` 的 `path` · `max_bytes` 两对）。
    // 10 → 11（`files.size` 的 `path` 一对）。
    // 11 → 14（`files.read.chunk` 的 `path` · `offset` · `len` 三对）。
    // 14 → 18（`files.grep` 的 `path` · `needle` · `ignore_ascii_case` · `limit` 四对）。
    // 18 → 21（`files.find`：`needle` · `ignore_ascii_case` 两对走了；`query` · `under` · `offset` · `seq` · `stream` 五对来了）。
    // 21 → 24（`files.find` 的 `sort` · `desc` · `scope` 三对）。
    // 24 → 25（`files.ls` 的 `dirs_only` 一对）。
    // 25 → 26（`files.ls` 的 `sort` 一对）。
    // 26 → 28（`files.ls` 的 `held` · `range` 两对）。
    // 28 → 31（`files.menu` 的 `picked` · `here` · `plan` 三对）。
    // 31 → 32（`files.menu` 的 `modes` 一对：给了权限位 ⇒ 回包带改权限框）。
    // 32 → 33（`files.case` 的 `path` 一对）。
    // 33 → 34（`files.ls` 的 `after` 一对）。
    assert_eq!(
        checked, 34,
        "行使的探针对数变了 —— 本条的射程跟着变了，先查探针表"
    );
    std::fs::remove_dir_all(&text_dir).ok();

    // ── ③ 阴性对照：**没声明**的参数必须不起作用 ───────────────────────────
    //
    // 🔴 没有这一格，一把「什么都判不同」的坏尺子照样全绿。
    //    用的正是当年那个鬼影：`files.ls` + `ignore_ascii_case`。
    //    入参类型不认得的键现在当场拒（`bad_args`），所以对照写成：两趟都给同一个认得的值（`limit` 同为 1000），答案必须相同。
    assert!(
        !req_fields("files.ls").contains("ignore_ascii_case"),
        "`files.ls` 又认 `ignore_ascii_case` 了 —— 那下面这条阴性对照就不是对照了"
    );
    let base = serde_json::json!({ "path": p(&fx.root), "limit": 1000 });
    let same = serde_json::json!({ "path": p(&fx.root), "limit": 1000 });
    assert_eq!(
        format!(
            "{:?}",
            answer("files.ls", &base, &Default::default()).map(steady)
        ),
        format!(
            "{:?}",
            answer("files.ls", &same, &Default::default()).map(steady)
        ),
        "同一份入参问两趟，答案居然变了 —— 那上面那一批「不同」证不了任何事"
    );
    assert!(
        matches!(
            answer(
                "files.ls",
                &serde_json::json!({ "path": p(&fx.root), "ignore_ascii_case": true }),
                &Default::default()
            ),
            Err(s) if s.code.as_deref() == Some("bad_args")
        ),
        "`files.ls` 收下了一个它不认得的键 —— 调用方会以为那个开关生效了"
    );
}

/// 比两答时摘掉 `seen`（这一问的时刻，每问都变；不是哪个入参读出来的）。
fn steady(mut v: serde_json::Value) -> serde_json::Value {
    if let Some(o) = v.as_object_mut() {
        o.remove("seen");
    }
    v
}

// ══════════════════════ 周期可查询 ══════════════════════

/// 🔴 「『定期重走』的周期……**必须可查询**，不许只活在代码里」。
#[test]
fn the_rewalk_interval_is_part_of_the_declared_surface_and_is_really_queryable() {
    let _lock = resident_lock();
    // ① 它是 `files-index-status` 回包类型里的一格（`cmd_wire::files::IndexStatusReply::rewalk_interval_secs`，编得过即在）；
    // ② 它在**真的回出去**的那个 JSON 里，而且等于声明的那个常量。
    let v = answer(
        "files.index.status",
        &serde_json::json!({}),
        &Default::default(),
    )
    .expect("status 不该失败");
    assert_eq!(
        v.get("rewalk_interval_secs").and_then(|x| x.as_u64()),
        Some(crate::files::index::REWALK_INTERVAL_SECS),
        "线上回的那个周期与声明的常量不是同一个数"
    );
    // ③ 界面要显示的那个「多久前更新的」也必须在同一个答案里
    //    （不许让用户猜为什么搜不到）。
    assert!(v.get("age_secs").is_some(), "新鲜度那个数没有真的回出去");
    // ④ 周期是个**有意义的正数**。0 会让 `stale` 恒真、界面永远显示「该重走了」。
    assert!(
        crate::files::index::REWALK_INTERVAL_SECS > 0,
        "重走周期是 0 —— 那个声明没有内容"
    );
}

/// **冷启动首建那个数**与重走周期**分开钉**，而且同样可查询。
///
/// 要求「单列一个数并在搜索界面显示」⇒ 它必须在 `files.index.status` 的**声明**字段表里、
/// 真的回出去、等于那个常量；而且它不能被周期那一格顶替（两个数各是各的）。
#[test]
fn the_cold_first_build_estimate_is_its_own_declared_and_queryable_number() {
    let _lock = resident_lock();
    let v = answer(
        "files.index.status",
        &serde_json::json!({}),
        &Default::default(),
    )
    .expect("status 不该失败");
    assert_eq!(
        v.get("cold_first_build_secs").and_then(|x| x.as_u64()),
        Some(crate::files::index::COLD_FIRST_BUILD_SECS),
        "线上回的那个首建估计与声明的常量不是同一个数"
    );
    // 「单列」：它不是周期那个数换了个名字（两个数都从同一个答案里取，各对各的常量）。
    assert_ne!(
        crate::files::index::COLD_FIRST_BUILD_SECS,
        crate::files::index::REWALK_INTERVAL_SECS,
        "首建估计与重走周期是同一个数 —— 那就不是「单列」，是同一个数报了两遍"
    );
    assert!(
        crate::files::index::COLD_FIRST_BUILD_SECS > 0,
        "首建估计是 0 —— 界面上会说「约 0 秒」，那句话没有内容"
    );
}

// ══════════════════════ 原始字节那一条 ══════════════════════

/// 有损解码的那几个调用（每个为什么有损写在旁边）。
fn lossy_calls() -> Vec<String> {
    [
        ("to_string", "_lossy"), // `OsStr`/`Path` → String，非法字节变替换字符
        ("from_utf8", "_lossy"), // 同上，字节那一侧
        ("to_str", "_lossy"),    // 同族的第三个写法
        (".dis", "play()"),      // `Path` 的 Display 也是有损的
    ]
    .iter()
    .map(|(a, b)| format!("{a}{b}"))
    .collect()
}

/// 一段源码里的有损解码命中 —— **抬成纯函数**，好让下面那条正题与
/// 它的阳性对照量**同一把尺子**（尺子一分叉，红灯就开始骗人）。
fn lossy_hits(label: &str, src: &str) -> Vec<String> {
    let mut out = Vec::new();
    for n in lossy_calls() {
        if src.contains(n.as_str()) {
            out.push(format!("  {label}: {n}"));
        }
    }
    out
}

/// 🔴 本族**一处有损解码都没有**。
#[test]
fn no_lossy_decode_anywhere_in_the_family() {
    let mut bad: Vec<String> = Vec::new();
    for (name, src) in family_sources() {
        bad.extend(lossy_hits(&format!("files/{name}"), &src));
    }
    assert_eq!(
        bad,
        Vec::<String>::new(),
        "本族里出现了有损解码：\n{}\n\n\
         🔴：非 UTF-8 文件名「库层有损解码，**寻址不到**」。\n\
         「寻址不到」不是显示难看 —— 解过一次之后，回程拿着那串替换字符去找的\n\
         是一个**不存在的名字**。\n\
         ⇒ 要把路径变成人话，那件事归**界面**；后端这一侧一路走字节\n\
           （`cmd_wire::files::WirePath` 给的两种形都是双向无损的）。",
        bad.join("\n")
    );
}

/// 🔴 **只给人看、不拿回去寻址**的那几个 `win_path_core` 函数：本族「不做有损解码」的唯一一类例外，每一项带理由。
/// 有损发生在别的 crate 里，上面那几根针扫族内源码咬不到 ⇒ 这里按名字登记，下面那一条两向对。
const SHOWN_ONLY: &[(&str, &str)] = &[(
    "shown",
    "句子里给人读的路径（`said` · `scope_text` 这一类）：非 UTF-8 的字节变替换字符，只给人读；寻址仍走回包的原始字节",
)];

/// `win_path_core` 里自身有损的那几个函数（函数体里咬得到 [`lossy_calls`] 的某一根针）。
fn win_path_core_lossy_fns() -> std::collections::BTreeSet<String> {
    // 整个包的源码（子模块里的也算）。
    let dir = guard_core::addr::repo_src_root().join("common/win-path-core/src");
    let all = guard_core::scan_tree!(&dir, &["rs"]);
    assert!(!all.is_empty(), "读不到 {} 底下的源码", dir.display());
    let fns: std::collections::BTreeSet<String> =
        all.iter().flat_map(|(_, src)| lossy_fns_of(src)).collect();
    // ★ 反空真：登记表里每一项都切得出来（切坏了 ⇒ 下面那一条对空集恒绿）。
    for (n, _) in SHOWN_ONLY {
        assert!(
            fns.contains(*n),
            "从 win-path-core 里切不出登记的 `{n}` —— 采集坏了，或那个函数已不在"
        );
    }
    fns
}

fn ident_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// `word` 在 `code` 里作为一整个标识符出现的那几处（左右都不是标识符字符）。
fn word_at<'a>(code: &'a str, word: &'a str) -> impl Iterator<Item = usize> + 'a {
    code.match_indices(word)
        .map(|(at, _)| at)
        .filter(move |&at| {
            let left_ok = code[..at]
                .chars()
                .next_back()
                .is_none_or(|c| !ident_char(c));
            let right_ok = code[at + word.len()..]
                .chars()
                .next()
                .is_none_or(|c| !ident_char(c));
            left_ok && right_ok
        })
}

/// 一份源码里自身有损的那几个函数名（纯函数，好拿合成的源码验采集咬不咬得到）：
/// 每一个 `fn`（顶格 · 缩进 · 子模块 · `impl` 块里 · 带不带 `pub` 都算），函数体算到下一个 `fn` 为止；
/// 注释与字符串先抹掉（文档里提到 `to_string_lossy` 不算有损）。
fn lossy_fns_of(src: &str) -> std::collections::BTreeSet<String> {
    let code = guard_core::code_only(src);
    // `fn` 后面跟空白才是一个函数的开头（签名里的函数指针类型是 `fn(`）。
    let starts: Vec<usize> = word_at(&code, "fn")
        .filter(|&at| code[at + 2..].starts_with(char::is_whitespace))
        .collect();
    starts
        .iter()
        .enumerate()
        .filter_map(|(k, &at)| {
            let seg = &code[at + 2..starts.get(k + 1).copied().unwrap_or(code.len())];
            let name: String = seg
                .trim_start()
                .chars()
                .take_while(|c| ident_char(*c))
                .collect();
            (!name.is_empty() && !lossy_hits("win-path-core", seg).is_empty()).then_some(name)
        })
        .collect()
}

/// 本族用到的那几个有损的 `win_path_core` 函数。
fn family_win_path_calls(
    lossy: &std::collections::BTreeSet<String>,
) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    for (_, src) in family_sources() {
        out.extend(win_path_names_in(&src, lossy));
    }
    out
}

/// 一份源码里用到的 `lossy` 那几个函数（纯函数）：`win_path_core::x` · 包起了别名之后 `别名::x` · 经 `use win_path_core::…` 引进来的名字，
/// 都算用到；同名的字段 · 局部变量不算（没经这个包的路径进来）。注释 · 串里的不算（只剩注释里那一句时不许算「调到」）。
fn win_path_names_in(
    src: &str,
    lossy: &std::collections::BTreeSet<String>,
) -> std::collections::BTreeSet<String> {
    const CRATE: &str = "win_path_core";
    let code = guard_core::code_only(src);
    let mut prefixes = vec![CRATE.to_string()];
    let mut imported = std::collections::BTreeSet::new();
    for at in word_at(&code, "use") {
        let stmt = &code[at..code[at..].find(';').map_or(code.len(), |e| at + e)];
        if word_at(stmt, CRATE).next().is_none() {
            continue;
        }
        let words: Vec<&str> = stmt
            .split(|c: char| !ident_char(c))
            .filter(|w| !w.is_empty())
            .collect();
        // `use win_path_core as w;` ⇒ `w::x` 也是这个包。
        for k in words.windows(3) {
            if k[0] == CRATE && k[1] == "as" {
                prefixes.push(k[2].to_string());
            }
        }
        imported.extend(words.into_iter().map(str::to_string));
    }
    lossy
        .iter()
        .filter(|n| {
            imported.contains(*n)
                || prefixes
                    .iter()
                    .any(|p| word_at(&code, &format!("{p}::{n}")).next().is_some())
        })
        .cloned()
        .collect()
}

fn names(xs: &[&str]) -> std::collections::BTreeSet<String> {
    xs.iter().map(|s| s.to_string()).collect()
}

/// ★ 采集咬得到几种别的写法：`use` 进来直接调 · 起别名再调；同名字段 · 局部变量不算。
#[test]
fn family_name_scan_bites_on_use_and_alias_forms_only() {
    let lossy = names(&["shown"]);
    for src in [
        "use win_path_core::shown;\nfn f(p: &[u8]) -> String { shown(p) }",
        "use win_path_core as w;\nfn f(p: &[u8]) -> String { w::shown(p) }",
        "use win_path_core::{self, shown as s};\nfn f(p: &[u8]) -> String { s(p) }",
        "use win_path_core::{other, shown};\nfn f(p: &[u8]) -> String { shown(p) }",
        "fn f(p: &[u8]) -> String { win_path_core::shown(p) }",
    ] {
        assert_eq!(win_path_names_in(src, &lossy), lossy, "咬不到：{src}");
    }
    // 同名的字段 · 局部变量不是调到它（不然「登记了却不再调」那一向永远红不了）。
    for src in [
        "struct S { shown: String }\nfn f(s: &S) -> &str { &s.shown }",
        "fn f() { let shown = 1; let _ = shown; }",
        "use win_path_core::other;\nfn f() { let shown = other(); }",
    ] {
        assert!(win_path_names_in(src, &lossy).is_empty(), "误报：{src}");
    }
    // 注释与字符串里提到的不算；名字只是更长标识符的一段也不算。
    assert!(win_path_names_in("// shown(p)\nfn f() { let _ = \"shown\"; }", &lossy).is_empty());
    assert!(win_path_names_in("fn f() { unshown(p); shown_at(p) }", &lossy).is_empty());
}

/// ★ 有损函数放在子模块里 · `impl` 块里 · 缩进的、不带 `pub` 的，都采集得到。
#[test]
fn lossy_fn_scan_bites_on_nested_and_indented_fns() {
    let src = "\
pub mod sub {
    pub fn deep(p: &[u8]) -> String { String::from_utf8_lossy(p).into_owned() }
}
pub struct W;
impl W {
    pub fn method(&self, p: &std::path::Path) -> String { p.to_string_lossy().into_owned() }
}
fn private(p: &std::path::Path) -> String { p.display().to_string() }
pub fn clean(p: &[u8]) -> Vec<u8> { p.to_vec() }
pub fn via_ptr(p: &[u8], keep: fn(&[u8]) -> Vec<u8>) -> String { String::from_utf8_lossy(&keep(p)).into_owned() }
";
    // 签名里的函数指针类型（`fn(`）不算一个新函数的开头：函数体不被截断。
    assert_eq!(
        lossy_fns_of(src),
        names(&["deep", "method", "private", "via_ptr"])
    );
}

/// 🔴 族里经 `win_path_core` 转一手的有损解码，恰好是登记在 [`SHOWN_ONLY`] 里的那几样：
/// 多调一个有损的没登记 ⇒ 红（新的例外要写理由）；登记了却不再有损或族里不再调 ⇒ 也红（表要跟着删）。
#[test]
fn every_lossy_win_path_helper_the_family_calls_is_registered_with_a_reason() {
    let lossy = win_path_core_lossy_fns();
    let called: std::collections::BTreeSet<String> = family_win_path_calls(&lossy)
        .into_iter()
        .filter(|n| lossy.contains(n))
        .collect();
    let registered: std::collections::BTreeSet<String> =
        SHOWN_ONLY.iter().map(|(n, _)| n.to_string()).collect();
    assert_eq!(
        called, registered,
        "族里调到的有损 `win_path_core` 函数与「只给人看」登记表对不上（左：调到且有损；右：登记的）"
    );
    for (n, why) in SHOWN_ONLY {
        assert!(!why.trim().is_empty(), "`{n}` 登记了却没写理由");
    }
}

/// **阳性对照的语料** —— 逐条**独立写出来**的有损解码调用。
///
/// 🔴 与 [`WRITE_SAMPLES`] 同一条理由（那里有整段说明）：样本**不许**由针拼出来。
/// 针拼错时，自拼的样本会跟着错，两侧同源 ⇒ 恒真。
const LOSSY_SAMPLES: &[&str] = &[
    "let s = p.to_string_lossy().to_string();",
    "let s = String::from_utf8_lossy(&bytes);",
    "let s = os.to_str_lossy();",
    "eprintln!(\"{}\", p.display());",
];

/// ★★ **阳性对照**：每一段真的有损的代码，必须被那几根针咬住。
#[test]
fn every_lossy_needle_really_bites_on_an_independently_written_sample() {
    assert_eq!(
        lossy_calls().len(),
        4,
        "有损解码的 needle 条数变了 —— 回来把这个数改对，并说清加/减的是哪一条"
    );
    for s in LOSSY_SAMPLES {
        assert!(
            !lossy_hits("sample", s).is_empty(),
            "这一段是有损解码，针却没咬住：\n  {s}\n\
             ⇒ 对应那根针拼错了，或者表里少了它那一条。"
        );
    }
    // ★ 反向那半：每一根针都得**至少有一条**语料在行使它。
    let unexercised: Vec<String> = lossy_calls()
        .into_iter()
        .filter(|n| !LOSSY_SAMPLES.iter().any(|s| s.contains(n.as_str())))
        .collect();
    assert_eq!(
        unexercised,
        Vec::<String>::new(),
        "这几根针没有任何一条阳性语料在行使它们 —— 它们没被验过"
    );
    // ★ 阴性对照：走原始字节的代码不许被判成有损。
    assert_eq!(
        lossy_hits("clean", "let b = p.as_os_str().as_encoded_bytes();"),
        Vec::<String>::new(),
        "一段走原始字节的代码被判成了有损解码 —— 那会逼人绕开这条判据"
    );
}

/// 类型名是个**闭集**，住线上类型 [`FileKind`]：真回出去的那个词解得回它。
#[test]
fn the_kind_names_are_a_closed_set_with_one_home() {
    let _lock = resident_lock();
    let fx = crate::files::index::tests::make_tree("kinds", 1, 1, 0);
    let v = answer(
        "files.ls",
        &serde_json::json!({"path": fx.root.to_str().expect("夹具路径是 ASCII")}),
        &Default::default(),
    )
    .expect("ls 不该失败");
    let rows = ls_rows(&v);
    assert_eq!(rows.len(), 1, "夹具根下只有一个子目录");
    let kind = rows[0]
        .get("kind")
        .and_then(|k| k.as_str())
        .expect("每行都要有 kind");
    assert_eq!(
        serde_json::from_value::<FileKind>(serde_json::json!(kind)).ok(),
        Some(FileKind::Dir),
        "真的回出去的类型名 `{kind}` 不在那个闭集里，或者夹具根下那一项不是目录"
    );
}

/// `files.stat` / `files.ls` 的路径参数**坏了就拒**，不猜。
#[test]
fn a_malformed_path_argument_is_refused_with_its_own_code() {
    let _lock = resident_lock();
    // 形状不对（缺 · 不是字符串也不是 `{"b16"}` · 十六进制坏了）在解入参那一步拒 ⇒ `bad_args`；解得出、却是空的 ⇒ `bad_path`。
    for (cap, args, want) in [
        ("files.stat", serde_json::json!({}), "bad_args"),
        ("files.stat", serde_json::json!({"path": 7}), "bad_args"),
        ("files.stat", serde_json::json!({"path": ""}), "bad_path"),
        (
            "files.ls",
            serde_json::json!({"path": {"b16": "zz"}}),
            "bad_args",
        ),
        (
            "files.ls",
            serde_json::json!({"path": {"b16": ""}}),
            "bad_path",
        ),
    ] {
        let got = answer(cap, &args, &Default::default());
        assert!(
            matches!(&got, Err(s) if s.code.as_deref() == Some(want)),
            "`{cap}` 对 {args:?} 没有回 `{want}`，回的是 {got:?}"
        );
    }
    // `find` 那一侧是另一个码 —— 两条路的诊断不许混成一句。
    assert!(
        matches!(
            answer("files.find", &serde_json::json!({}), &Default::default()),
            Err(s) if s.code.as_deref() == Some("bad_args")
        ),
        "`files.find` 少了 `query` 却没回 `bad_args`"
    );
}

// ══════════════════════ 第七、第八条 ══════════════════════
//
// 窗口换走通道的那两问。每条都**正控 ＋ 阴性对照同拍**：只验「该拒的拒了」，
// 一个恒 `Err` 的实现也全绿；只验「该成的成了」，一个不设上限的实现也全绿。

/// 一个本格独占的临时目录（`tag` 区分用例，`pid` 区分并发跑的进程）。
fn f7a_dir(tag: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("ccm-f7a-{tag}-{}", std::process::id()));
    std::fs::remove_dir_all(&d).ok();
    std::fs::create_dir_all(&d).expect("建夹具目录");
    d
}

fn path_json(p: &std::path::Path) -> serde_json::Value {
    serde_json::Value::String(p.to_str().expect("夹具路径是 ASCII").to_string())
}

/// ★ 放得下的那一份**整份、逐字节**回来；回参的键 == 声明的 `fields`（两向）。
#[test]
fn a_text_under_the_cap_comes_back_whole_and_its_keys_are_the_declared_fields() {
    let d = f7a_dir("rt-ok");
    let f = d.join("note.md");
    let body = "第一行\n second line\n\ttab\n";
    std::fs::write(&f, body).expect("铺");
    let v = answer(
        "files.read.text",
        &serde_json::json!({ "path": path_json(&f), "max_bytes": 4096 }),
        &Default::default(),
    )
    .expect("一份放得下的 UTF-8 文本被拒了");
    assert_eq!(
        v["text"].as_str(),
        Some(body),
        "回来的文本与盘上那份不逐字节相等"
    );
    assert_eq!(v["bytes"].as_u64(), Some(body.len() as u64));
    std::fs::remove_dir_all(&d).ok();
}

/// 🔴 **超上限整趟拒、不截断** —— 恰好在上限上的那一份照收，多一个字节就拒，
/// 而且拒的那一趟**一个字都不交**（不是交半份）。
#[test]
fn one_byte_over_the_cap_is_refused_whole_and_exactly_at_the_cap_is_not() {
    let d = f7a_dir("rt-cap");
    let f = d.join("n.txt");
    std::fs::write(&f, "x".repeat(100)).expect("铺");
    let at = answer(
        "files.read.text",
        &serde_json::json!({ "path": path_json(&f), "max_bytes": 100 }),
        &Default::default(),
    )
    .expect("恰好等于上限的那一份被拒了 —— 上限是「最多」，不是「少于」");
    assert_eq!(at["bytes"].as_u64(), Some(100));
    let over = answer(
        "files.read.text",
        &serde_json::json!({ "path": path_json(&f), "max_bytes": 99 }),
        &Default::default(),
    );
    match over {
        Err(s) if s.code.as_deref() == Some("too_large") => assert!(
            copy_core::copy_matches_with("beFilesRead.text.tooLarge", &[("over", "1")], &s.said),
            "拒了，但那句话没说多了多少（用户据此知道要删掉多少）：{}",
            s.said
        ),
        other => panic!("🔴 超上限一个字节没被整趟拒（截断了？）：{other:?}"),
    }
    std::fs::remove_dir_all(&d).ok();
}
/// ★ `files.home`：有就交、说不出就拒（没有 / 空 / 相对 三形），**不拿别处兜底**。
///
/// ⚠ 喂的是纯函数 [`super::home_from`]，不去改测试进程的环境（理由在它的头注）。
/// 活的那一趟另判一格：本机这台后端真答得出一条**绝对**路径（正控，不与环境对答案）。
#[test]
fn home_is_given_when_the_environment_has_one_and_refused_otherwise() {
    let ok = serde_json::to_value(
        super::home_from(Some("/home/someone".into())).expect("一条绝对路径被拒了"),
    )
    .unwrap();
    assert_eq!(ok["path"].as_str(), Some("/home/someone"));
    for (h, what) in [
        (None, "没有"),
        (Some(std::ffi::OsString::new()), "空串"),
        (Some("relative/home".into()), "相对路径"),
    ] {
        let got = super::home_from(h);
        assert!(
            matches!(
                &got,
                Err(s) if s.code.as_deref() == Some("no_home")
            ),
            "home 是「{what}」时没有回 `no_home`，回的是 {got:?} —— 那就是在猜一个起点"
        );
    }
    #[cfg(unix)]
    {
        let live = answer("files.home", &serde_json::json!({}), &Default::default())
            .expect("本机这台后端说不出 home");
        let p = live["path"].as_str().expect("本机 home 是 UTF-8");
        assert!(p.starts_with('/'), "本机答出来的 home 不是绝对路径：{p}");
    }
}

// ══════════════════════ `files.stat` 送权限位 ══════════════════════
//
// 要求：文件窗口改权限时显示现值（窗口做不到、缺后端读口）·
// （P1）。

/// P1：`files.stat` 真回的键集 == 声明的 `fields`（两向，真调一次）；`mode` 就是那个文件此刻的低 12 位。
/// 异源：期望值由测试自己用 `set_permissions` 设下去（`0o640` / `0o4755` 两个真能设的值，第二个带 setuid 位 ——
/// 掩码若只取低 9 位就少了它）。
#[cfg(unix)]
#[test]
fn gp1_stat_reports_the_declared_fields_and_the_real_mode_bits() {
    use std::os::unix::fs::PermissionsExt as _;
    let _lock = resident_lock();
    let d = f7a_dir("gp1-mode");
    let f = d.join("m.txt");
    std::fs::write(&f, b"x").expect("铺文件");
    for want in [0o640_u32, 0o4755] {
        std::fs::set_permissions(&f, std::fs::Permissions::from_mode(want)).expect("设权限");
        let v = answer(
            "files.stat",
            &serde_json::json!({ "path": path_json(&f) }),
            &Default::default(),
        )
        .expect("stat 一个在的文件不该失败");
        assert_eq!(
            v.get("mode").and_then(serde_json::Value::as_u64),
            Some(u64::from(want)),
            "`mode` 应当是 {want:o}，回的是 {v}"
        );
    }
    std::fs::remove_dir_all(&d).ok();
}

/// `files.read.chunk`：非 UTF-8 名按字节寻址、逐块读回拼起来 == 盘上那份；越过末尾 ⇒ 空块 `eof`；`len` 越界 ⇒ `bad_args`；目录 ⇒ `not_text`。
/// 要求住址：「经那台后端链路按字节寻址（b16 路径）分块读回」· 下载对远端只读（这一条纯读）。
#[test]
#[cfg(unix)]
fn a_non_utf8_file_is_read_back_chunk_by_chunk_byte_for_byte() {
    use std::os::unix::ffi::OsStrExt as _;
    let dir = std::env::temp_dir().join(format!("ccm-rc-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("夹具目录");
    let f = dir.join(std::ffi::OsStr::from_bytes(b"f\xfe.bin"));
    let body: Vec<u8> = (0..10_000u32).map(|i| (i % 253) as u8).collect();
    std::fs::write(&f, &body).expect("铺");
    let wire_at = w::WirePath::from(raw::path_bytes(&f));
    let at = serde_json::json!(wire_at);
    // 内容不进 JSON（过线时是应答后面跟着的原样体）：按类型问，读回的那一块在 `content`。
    let chunk = |offset: u64, len: u64| {
        crate::files::answer(
            w::ReadChunkReq {
                path: wire_at.clone(),
                offset,
                len,
            },
            &Default::default(),
        )
    };
    let (mut got, mut off) = (Vec::<u8>::new(), 0u64);
    // 有界：10 000 字节 / 4096 一块 ⇒ 三块读完；多转一圈就是 `eof` 没说实话。
    for round in 0.. {
        assert!(round < 4, "读了 {round} 块还没说 eof —— eof 不实");
        let v = chunk(off, 4096).expect("读一块被拒");
        assert_eq!(v.size, body.len() as u64);
        got.extend(&v.content);
        off = got.len() as u64;
        if v.eof {
            break;
        }
    }
    assert_eq!(got, body, "逐块拼回来不是盘上那份");
    let past = chunk(99_999, 10).unwrap();
    assert_eq!((past.content.as_slice(), past.eof), (&[][..], true));
    // 线上那一形（JSON）里没有内容那一格。
    let v = answer_wire(
        "files-read-chunk",
        &serde_json::json!({ "path": at, "offset": 0, "len": 4 }),
        &Default::default(),
    )
    .unwrap();
    assert!(v.get("content").is_none(), "{v}");
    let e = answer_wire(
        "files-read-chunk",
        &serde_json::json!({ "path": at, "offset": 0, "len": READ_CHUNK_MAX_BYTES.bytes + 1 }),
        &Default::default(),
    )
    .unwrap_err();
    assert_eq!(e.code.as_deref(), Some("bad_args"));
    let e = answer_wire(
        "files-read-chunk",
        &serde_json::json!({ "path": w::WirePath::from(raw::path_bytes(&dir)), "offset": 0, "len": 1 }),
        &Default::default(),
    )
    .unwrap_err();
    assert_eq!(e.code.as_deref(), Some("not_text"));
    std::fs::remove_dir_all(&dir).ok();
}

/// 指向目录的链接：`files-ls` 那一行 `kind` 照旧是 `symlink`（不跟），另带 `link_dir: true`；
/// 指向文件的 `false`；断链与非链接那几行不出这一格。
#[cfg(unix)]
#[test]
fn ls_says_which_symlinks_point_at_directories() {
    let d = f7a_dir("ls-link");
    let target = d.join("real-dir");
    std::fs::create_dir_all(&target).expect("建目标目录");
    std::fs::write(d.join("plain.txt"), b"x").expect("建文件");
    std::os::unix::fs::symlink(&target, d.join("to-dir")).expect("链接到目录");
    std::os::unix::fs::symlink(d.join("plain.txt"), d.join("to-file")).expect("链接到文件");
    std::os::unix::fs::symlink(d.join("nowhere"), d.join("dangling")).expect("断链");
    let v = answer(
        "files.ls",
        &serde_json::json!({ "path": path_json(&d) }),
        &Default::default(),
    )
    .expect("ls 不该失败");
    let mut got: Vec<(String, String, Option<bool>)> = ls_rows(&v)
        .iter()
        .map(|e| {
            let name = e["path"]
                .as_str()
                .unwrap()
                .rsplit('/')
                .next()
                .unwrap()
                .to_string();
            (
                name,
                e["kind"].as_str().unwrap().to_string(),
                e.get("link_dir").map(|b| b.as_bool().unwrap()),
            )
        })
        .collect();
    got.sort();
    let want = |n: &str, k: &str, l: Option<bool>| (n.to_string(), k.to_string(), l);
    assert_eq!(
        got,
        vec![
            want("dangling", "symlink", None),
            want("plain.txt", "file", None),
            want("real-dir", "dir", None),
            want("to-dir", "symlink", Some(true)),
            want("to-file", "symlink", Some(false)),
        ]
    );
    std::fs::remove_dir_all(&d).ok();
}

/// 列目录时读不出的那几项照数、不静默跳过：`files-ls` 回 `unreadable`（窗口照截断那样说一句）。
#[test]
fn a_directory_entry_that_cannot_be_read_is_counted_not_skipped() {
    let mut n = 0usize;
    let items: Vec<std::io::Result<u8>> = vec![
        Ok(1),
        Err(std::io::Error::other("坏的一项")),
        Ok(2),
        Err(std::io::Error::other("又一项")),
    ];
    let got: Vec<u8> = readable(items, &mut n).collect();
    assert_eq!((got, n), (vec![1, 2], 2));
    // 帧面那一条带着这一格（读得全时是 0，不是缺席）。
    let dir = std::env::temp_dir().join(format!("ccm-ls-unreadable-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a"), b"").unwrap();
    let v = answer(
        "files.ls",
        &serde_json::json!({ "path": dir.to_string_lossy() }),
        &Default::default(),
    )
    .unwrap();
    assert_eq!(v["head"]["info"]["unreadable"], serde_json::json!(0));
    std::fs::remove_dir_all(&dir).ok();
}

/// 列目录与问元数据回的修改时间旁边各有两格：`mtime_text`（列里那一格：今天 `HH:MM` · 今年 `MM-DD` · 往年带年）与
/// `mtime_full`（`YYYY-MM-DD HH:MM:SS`），都按这台本地钟写好（文件窗口照抄、不换算）；声明表里也列着这两格。
#[test]
fn ls_and_stat_carry_mtime_texts_written_by_this_machine() {
    let dir = std::env::temp_dir().join(format!("p15-mtime-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("a.txt");
    std::fs::write(&f, b"x").unwrap();
    let ls = answer(
        "files.ls",
        &serde_json::json!({"path": dir.to_string_lossy()}),
        &Default::default(),
    )
    .expect("ls");
    let e = &ls_rows(&ls)[0];
    let t = e["mtime_secs"].as_u64().expect("这一项有修改时间");
    let (short, full) =
        crate::common::time::mtime_texts_now(t, &crate::common::time::Tz::default());
    assert_eq!(
        (e["mtime_text"].as_str(), e["mtime_full"].as_str()),
        (Some(short.as_str()), Some(full.as_str()))
    );
    let st = answer(
        "files.stat",
        &serde_json::json!({"path": f.to_string_lossy()}),
        &Default::default(),
    )
    .expect("stat");
    assert_eq!(
        (st["mtime_text"].as_str(), st["mtime_full"].as_str()),
        (Some(short.as_str()), Some(full.as_str()))
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `files-ls` 头与每一行带这台按自己的家目录写好的显示形（`~/…`）；家目录外的照原样。两端照抄，不自己缩。
#[cfg(unix)]
#[test]
fn ls_carries_the_shown_form_written_against_this_machines_home() {
    let home = crate::platform::paths::home_dir().expect("测试档的家是沙箱");
    let rel = format!("ccm-ls-shown-{}", std::process::id());
    let d = home.join(&rel);
    std::fs::remove_dir_all(&d).ok();
    std::fs::create_dir_all(d.join("a")).unwrap();
    let v = answer(
        "files.ls",
        &serde_json::json!({ "path": path_json(&d) }),
        &Default::default(),
    )
    .expect("ls 不该失败");
    assert_eq!(v["head"]["info"]["shown"], format!("~/{rel}"), "{v}");
    assert_eq!(ls_rows(&v)[0]["shown"], format!("~/{rel}/a"));
    std::fs::remove_dir_all(&d).ok();
    let out = f7a_dir("ls-shown");
    let v = answer(
        "files.ls",
        &serde_json::json!({ "path": path_json(&out) }),
        &Default::default(),
    )
    .expect("ls 不该失败");
    if !out.starts_with(&home) {
        assert_eq!(v["head"]["info"]["shown"], out.to_str().unwrap());
    }
}

/// `files-ls` 收 `~` 开头的路径（`~` · `~/…` · `~\…`）：按这台的家目录展开再读，面包屑最后一段是展开后的绝对路径。手机不自己拼家目录。
#[cfg(unix)]
#[test]
fn ls_expands_a_leading_tilde_against_this_machines_home() {
    let home = crate::platform::paths::home_dir().expect("测试档的家是沙箱");
    let rel = format!("ccm-ls-tilde-{}", std::process::id());
    let d = home.join(&rel);
    std::fs::remove_dir_all(&d).ok();
    std::fs::create_dir_all(d.join("a")).unwrap();
    for asked in [format!("~/{rel}"), format!("~\\{rel}")] {
        let v = answer(
            "files.ls",
            &serde_json::json!({ "path": asked }),
            &Default::default(),
        )
        .unwrap_or_else(|e| panic!("`{asked}` 没按家目录展开：{e:?}"));
        assert_eq!(ls_rows(&v)[0]["name"], "a", "{asked}：{v}");
        let crumbs = v["head"]["info"]["crumbs"].as_array().expect("带面包屑");
        assert_eq!(
            crumbs.last().unwrap()["path"],
            d.to_str().unwrap(),
            "{asked}：面包屑最后一段该是展开后的绝对路径"
        );
    }
    let v = answer(
        "files.ls",
        &serde_json::json!({ "path": "~" }),
        &Default::default(),
    )
    .expect("`~` 就是家目录");
    assert!(
        ls_rows(&v).iter().any(|r| r["name"] == rel.as_str()),
        "`~` 列出的不是家目录：{v}"
    );
    std::fs::remove_dir_all(&d).ok();
}

/// `files-ls` 的顺序由后端排：目录（含指向目录的链接）在前，再按那一列（名称小写 A 在前 · 大小大的在前 · 时间新的在前，
/// `reverse` 只反那一列），截断在排好之后；每行带末段名，回包带上一级与根到这一级的每一段（按这台的分隔符切）。
#[cfg(unix)]
#[test]
fn ls_orders_names_and_crumbs_on_the_backend() {
    let d = f7a_dir("ls-order");
    std::fs::create_dir_all(d.join("zdir")).unwrap();
    std::fs::create_dir_all(d.join("Adir")).unwrap();
    std::os::unix::fs::symlink(d.join("zdir"), d.join("mlink")).unwrap();
    std::fs::write(d.join("b.txt"), vec![0u8; 30]).unwrap();
    std::fs::write(d.join("A.txt"), vec![0u8; 10]).unwrap();
    std::fs::write(d.join("c.txt"), vec![0u8; 20]).unwrap();
    let ls = |extra: serde_json::Value| {
        let mut args = serde_json::json!({ "path": path_json(&d) });
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        answer("files.ls", &args, &Default::default()).expect("ls 不该失败")
    };
    let names = |v: &serde_json::Value| -> Vec<String> {
        ls_rows(v)
            .iter()
            .map(|e| e["name"].as_str().unwrap().to_string())
            .collect()
    };
    let by_name = ls(serde_json::json!({}));
    assert_eq!(
        names(&by_name),
        ["Adir", "mlink", "zdir", "A.txt", "b.txt", "c.txt"]
    );
    assert_eq!(
        names(&ls(serde_json::json!({"sort": {"by": "size"}}))),
        ["Adir", "mlink", "zdir", "b.txt", "c.txt", "A.txt"],
        "大小大的在前；目录相持按名称"
    );
    assert_eq!(
        names(&ls(
            serde_json::json!({"sort": {"by": "name", "reverse": true}})
        )),
        ["zdir", "mlink", "Adir", "c.txt", "b.txt", "A.txt"],
        "反过来只反那一列，目录照旧在前"
    );
    let cut = ls(serde_json::json!({"limit": 4}));
    assert_eq!(
        names(&cut),
        ["Adir", "mlink", "zdir", "A.txt"],
        "截在排好之后"
    );
    assert_eq!(
        (
            cut["head"]["info"]["truncated"].as_bool(),
            cut["head"]["info"]["total"].as_u64(),
            cut["head"]["total"].as_u64()
        ),
        (Some(true), Some(6), Some(4)),
        "目录里读到六项、这一份截成四项"
    );
    // 上一级与各段。
    let here = d.to_string_lossy().into_owned();
    assert_eq!(
        by_name["head"]["info"]["up"].as_str(),
        d.parent()
            .map(|p| p.to_string_lossy().into_owned())
            .as_deref()
    );
    let crumbs: Vec<(String, String)> = by_name["head"]["info"]["crumbs"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["name"].as_str().unwrap().to_string(),
                c["path"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(crumbs.first().map(|c| c.0.as_str()), Some("/"));
    assert_eq!(crumbs.last().map(|c| c.1.as_str()), Some(here.as_str()));
    let mut acc = std::path::PathBuf::new();
    for (name, path) in &crumbs {
        acc.push(name);
        assert_eq!(
            acc.to_string_lossy(),
            *path,
            "每一段的路径 ＝ 前面各段接上它"
        );
    }
    let root = answer(
        "files.ls",
        &serde_json::json!({ "path": "/" }),
        &Default::default(),
    )
    .unwrap();
    assert_eq!(
        root["head"]["info"]["up"],
        serde_json::Value::Null,
        "到顶没有上一级"
    );
    std::fs::remove_dir_all(&d).ok();
}

/// `files-ls` 每行的 `hidden` 由这台判：名字点开头算，`.` 开头以外的不算（窗口与手机照摆，不自己按名字判）。
#[test]
fn ls_marks_hidden_rows_on_the_backend() {
    let d = f7a_dir("ls-hidden");
    std::fs::write(d.join(".env"), b"x").unwrap();
    std::fs::create_dir_all(d.join(".cache")).unwrap();
    std::fs::write(d.join("a.txt"), b"x").unwrap();
    let v = answer(
        "files.ls",
        &serde_json::json!({ "path": path_json(&d) }),
        &Default::default(),
    )
    .expect("ls 不该失败");
    let got: Vec<(String, Option<bool>)> = ls_rows(&v)
        .iter()
        .map(|e| {
            (
                e["name"].as_str().unwrap().to_string(),
                e["hidden"].as_bool(),
            )
        })
        .collect();
    std::fs::remove_dir_all(&d).ok();
    assert_eq!(
        got,
        [
            (".cache".to_string(), Some(true)),
            (".env".to_string(), Some(true)),
            ("a.txt".to_string(), Some(false)),
        ]
    );
}

/// `files-ls` 带 `range`：只给排好的那一窗、每行与整份里同位置那几行逐格相等，两个总数照整份；
/// 带着那一窗的记号再要整份 ⇒ 只补余下的那几行（那一窗里没变的不再给）。
#[test]
fn ls_answers_one_window_and_then_only_the_rest() {
    let d = f7a_dir("ls-window");
    for i in 0..7 {
        std::fs::write(d.join(format!("f{i}.txt")), vec![0u8; i]).unwrap();
    }
    let ask = |extra: serde_json::Value| {
        let mut args = serde_json::json!({ "path": path_json(&d) });
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        answer("files.ls", &args, &Default::default()).expect("ls 不该失败")
    };
    let whole = ls_rows(&ask(serde_json::json!({})));
    let win = ask(serde_json::json!({"range": {"from": 2, "limit": 3}}));
    let got = ls_rows(&win);
    assert_eq!(
        got,
        whole[2..5].to_vec(),
        "那一窗与整份里同位置那几行逐格相等"
    );
    assert_eq!(
        (
            win["head"]["total"].as_u64(),
            win["head"]["info"]["total"].as_u64()
        ),
        (Some(7), Some(7)),
        "两个总数照整份"
    );
    let rest = ask(serde_json::json!({"held": win["held"].clone()}));
    std::fs::remove_dir_all(&d).ok();
    let mut up: Vec<String> = rest["up"]
        .as_object()
        .expect("带记号的回包带 up")
        .keys()
        .cloned()
        .collect();
    up.sort();
    assert_eq!(
        up,
        ["f0.txt", "f1.txt", "f5.txt", "f6.txt"],
        "只补那一窗以外的"
    );
}

/// `files-ls` 续页：`limit` 截一页、`next` 是这一页最后一行的键，照它交回 `after` 续 ⇒
/// 各页合起来恰是整份的先后、不重不漏，末页没有 `next`；`total` 恒是整份几项。按大小倒排也一样。
#[test]
fn ls_pages_follow_next_and_add_up_to_the_whole() {
    let d = f7a_dir("ls-pages");
    for i in 0..7 {
        std::fs::write(d.join(format!("f{i}.txt")), vec![0u8; i]).unwrap();
    }
    let ask = |extra: serde_json::Value| {
        let mut args = serde_json::json!({ "path": path_json(&d) });
        args.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        answer("files.ls", &args, &Default::default()).expect("ls 不该失败")
    };
    for sort in [
        serde_json::json!({"by": "name"}),
        serde_json::json!({"by": "size", "reverse": true}),
    ] {
        let whole: Vec<serde_json::Value> = ask(serde_json::json!({"sort": sort}))["order"]
            .as_array()
            .expect("整份带先后")
            .clone();
        assert_eq!(whole.len(), 7);
        let mut got: Vec<serde_json::Value> = Vec::new();
        let mut after: Option<serde_json::Value> = None;
        let mut pages = 0;
        loop {
            let mut extra = serde_json::json!({"sort": sort, "limit": 3});
            if let Some(a) = &after {
                extra["after"] = a.clone();
            }
            let page = ask(extra);
            pages += 1;
            let order = page["order"].as_array().expect("整份带先后").clone();
            let info = &page["head"]["info"];
            assert_eq!(info["total"].as_u64(), Some(7), "总数恒是整份：{page}");
            match info.get("next") {
                Some(n) => {
                    assert_eq!(Some(n), order.last(), "`next` 是这一页最后一行的键");
                    assert_eq!(info["truncated"], serde_json::json!(true));
                    assert_eq!(
                        info["exact"],
                        serde_json::json!(true),
                        "整份读齐才排 ⇒ 总数是准数"
                    );
                    assert_eq!(order.len(), 3, "没到末页 ⇒ 满一页");
                    after = Some(n.clone());
                }
                None => {
                    assert_eq!(info["truncated"], serde_json::json!(false), "末页不算截了");
                    assert!(info.get("exact").is_none(), "没截 ⇒ 不带 `exact`：{page}");
                    got.extend(order);
                    break;
                }
            }
            got.extend(order);
            assert!(pages < 5, "续不到头");
        }
        assert_eq!(pages, 3, "7 项、一页 3 条 ⇒ 三页");
        assert_eq!(got, whole, "各页合起来恰是整份的先后（{sort}）");
    }
    std::fs::remove_dir_all(&d).ok();
}

/// 不给 `limit` 也不给 `after` ⇒ 回包里没有 `next` · `exact` 这两格（缺省上限截下的那一答也一样）；
/// 给了 `limit`、截了才带；`after` 指着一项此刻不在这份列表里的 ⇒ `bad_args`，不猜位置、不从头列。
#[test]
fn ls_without_limit_or_after_has_no_next_and_a_stale_after_is_refused() {
    let d = f7a_dir("ls-after-stale");
    for i in 0..=DEFAULT_LIMIT {
        std::fs::write(d.join(format!("f{i:05}")), b"").unwrap();
    }
    let ask = |args: serde_json::Value| answer("files.ls", &args, &Default::default());
    let bare = ask(serde_json::json!({ "path": path_json(&d) })).expect("ls 不该失败");
    let info = bare["head"]["info"].as_object().expect("头");
    assert_eq!(info["truncated"], serde_json::json!(true), "缺省上限截了");
    assert!(
        !info.contains_key("next") && !info.contains_key("exact"),
        "不给 `limit` · `after` ⇒ 不带 `next` · `exact`"
    );
    let given = ask(serde_json::json!({ "path": path_json(&d), "limit": DEFAULT_LIMIT }))
        .expect("ls 不该失败");
    assert_eq!(
        given["head"]["info"]["next"],
        serde_json::json!(format!("f{:05}", DEFAULT_LIMIT - 1)),
        "给了 `limit`、截了 ⇒ 带 `next`"
    );
    let stale = ask(serde_json::json!({ "path": path_json(&d), "after": "gone.txt" }));
    std::fs::remove_dir_all(&d).ok();
    assert!(
        matches!(&stale, Err(s) if s.code.as_deref() == Some("bad_args")),
        "对不上的 `after` 该拒：{stale:?}"
    );
}

/// 一份不带记号的 `files-ls` 回包（整份）照 `order` 摊开的那几行。
fn ls_rows(v: &serde_json::Value) -> Vec<serde_json::Value> {
    assert_eq!(
        v["whole"],
        serde_json::json!(true),
        "不带记号问该回整份：{v}"
    );
    v["order"]
        .as_array()
        .expect("整份带先后")
        .iter()
        .map(|k| v["up"][k.as_str().unwrap()].clone())
        .collect()
}

/// 带着上一次的记号再问同一个目录（同一种问法）。
fn ls_again(
    d: &std::path::Path,
    extra: serde_json::Value,
    held: &serde_json::Value,
) -> serde_json::Value {
    let mut args = serde_json::json!({ "path": path_json(d), "held": held });
    args.as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    answer("files.ls", &args, &Default::default()).expect("ls 不该失败")
}

fn up_keys(v: &serde_json::Value) -> Vec<String> {
    v["up"].as_object().unwrap().keys().cloned().collect()
}

/// 目录列表带记号问：同一目录再问 ⇒ `same`；外面新建一个文件 ⇒ `up` 只那一行、带新的先后；
/// 改一个文件的大小 ⇒ `up` 只那一行、按名称排时先后没变不带 `order`；换排法 ⇒ 整份。键是末段名。
#[test]
fn ls_answers_what_changed_since_the_held_one() {
    let d = f7a_dir("ls-held");
    std::fs::write(d.join("a.txt"), b"1").unwrap();
    std::fs::write(d.join("c.txt"), b"1").unwrap();
    let first = answer(
        "files.ls",
        &serde_json::json!({ "path": path_json(&d) }),
        &Default::default(),
    )
    .unwrap();
    assert_eq!(first["order"], serde_json::json!(["a.txt", "c.txt"]));

    let again = ls_again(&d, serde_json::json!({}), &first["held"]);
    assert_eq!(
        (
            &again["same"],
            &again["whole"],
            &again["order"],
            &again["head"]
        ),
        (
            &serde_json::json!(true),
            &serde_json::json!(false),
            &serde_json::Value::Null,
            &serde_json::Value::Null
        ),
        "什么都没动 ⇒ 没变：{again}"
    );
    assert!(up_keys(&again).is_empty());

    std::fs::write(d.join("b.txt"), b"1").unwrap();
    let added = ls_again(&d, serde_json::json!({}), &again["held"]);
    assert_eq!(up_keys(&added), ["b.txt"], "新建一个 ⇒ 只给那一行：{added}");
    assert_eq!(
        added["order"],
        serde_json::json!(["a.txt", "b.txt", "c.txt"])
    );
    assert_eq!(added["whole"], serde_json::json!(false));
    assert_eq!(
        added["head"]["total"],
        serde_json::json!(3),
        "项数变了 ⇒ 头带上"
    );

    std::fs::write(d.join("c.txt"), b"longer").unwrap();
    let grown = ls_again(&d, serde_json::json!({}), &added["held"]);
    assert_eq!(up_keys(&grown), ["c.txt"], "改了大小 ⇒ 只给那一行：{grown}");
    assert_eq!(
        grown["order"],
        serde_json::Value::Null,
        "按名称排、先后没变 ⇒ 不带"
    );
    assert_eq!(grown["up"]["c.txt"]["size"], serde_json::json!(6));

    let by_size = ls_again(
        &d,
        serde_json::json!({"sort": {"by": "size"}}),
        &grown["held"],
    );
    assert_eq!(
        by_size["whole"],
        serde_json::json!(true),
        "换了排法 ⇒ 整份：{by_size}"
    );
    assert_eq!(
        by_size["order"],
        serde_json::json!(["c.txt", "a.txt", "b.txt"])
    );
    std::fs::remove_dir_all(&d).ok();
}

/// `files-ls` 每一答都带 `seen`（这一问的时刻 ＋ 后端写好的「采样于 …」），它不进备忘的摘要：带记号重问、什么都没动 ⇒ 照旧 `same`，`seen` 照样带。
#[test]
fn ls_says_when_it_was_seen_without_breaking_same() {
    let d = f7a_dir("ls-seen");
    std::fs::write(d.join("a.txt"), b"1").unwrap();
    let before = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let first = answer(
        "files.ls",
        &serde_json::json!({ "path": path_json(&d) }),
        &Default::default(),
    )
    .unwrap();
    let at = first["seen"]["atMs"]
        .as_u64()
        .unwrap_or_else(|| panic!("整份回包带 seen.atMs：{first}"));
    assert!(at >= before, "seen 是这一问的时刻：{at} < {before}");
    let said = first["seen"]["said"]
        .as_str()
        .expect("seen.said 是写好的那一句");
    assert!(!said.is_empty());
    let again = ls_again(&d, serde_json::json!({}), &first["held"]);
    std::fs::remove_dir_all(&d).ok();
    assert_eq!(
        again["same"],
        serde_json::json!(true),
        "seen 进了摘要 ⇒ 带记号重问再也答不出没变：{again}"
    );
    assert!(
        again["seen"]["atMs"].as_u64().is_some_and(|t| t >= at),
        "没变的那一答也带 seen：{again}"
    );
}

/// `files-case`：翻转一段字母大小写读得到同一个节点 ⇒ 折；读不到 · 另一个节点 ⇒ 不折；翻不出（没有字母）⇒ 判不出（调用方照平台缺省）。
#[cfg(unix)]
#[test]
fn case_folding_is_judged_by_flipping_one_segment() {
    use crate::files::case_folds_by;
    let p = std::path::Path::new("/w/Docs");
    let same = |q: &std::path::Path| -> Option<(u64, u64)> {
        Some(if q.ends_with("dOCS") || q.ends_with("Docs") {
            (1, 7)
        } else {
            (9, 9)
        })
    };
    assert_eq!(
        case_folds_by(p, &same),
        Some(true),
        "翻过的那一份是同一个节点 ⇒ 折"
    );
    let gone =
        |q: &std::path::Path| -> Option<(u64, u64)> { q.ends_with("Docs").then_some((1, 7)) };
    assert_eq!(
        case_folds_by(p, &gone),
        Some(false),
        "翻过的那一份不在 ⇒ 不折"
    );
    let other = |q: &std::path::Path| -> Option<(u64, u64)> {
        Some(if q.ends_with("Docs") { (1, 7) } else { (1, 8) })
    };
    assert_eq!(
        case_folds_by(p, &other),
        Some(false),
        "翻过的那一份是另一个节点 ⇒ 不折"
    );
    let digits = std::path::Path::new("/1/2");
    assert_eq!(case_folds_by(digits, &same), None, "没有字母可翻 ⇒ 判不出");
    let missing = |_: &std::path::Path| -> Option<(u64, u64)> { None };
    assert_eq!(case_folds_by(p, &missing), None, "原路径都读不到 ⇒ 判不出");
    // 经命令面问：真盘上答得出一个布尔；空路径拒。
    let d = f7a_dir("case");
    let v = answer(
        "files.case",
        &serde_json::json!({ "path": path_json(&d) }),
        &Default::default(),
    )
    .unwrap();
    std::fs::remove_dir_all(&d).ok();
    assert!(v["folds"].is_boolean(), "{v}");
    assert!(matches!(
        answer("files.case", &serde_json::json!({ "path": "" }), &Default::default()),
        Err(s) if s.code.as_deref() == Some("bad_path")
    ));
}

/// 名字不是 UTF-8 的那一行键是 `\0` ＋ 十六进制（与 UTF-8 的名字撞不上），行里照旧带原字节。
#[cfg(unix)]
#[test]
fn a_non_utf8_name_keys_its_row_losslessly() {
    use std::os::unix::ffi::OsStrExt;
    let d = f7a_dir("ls-key");
    std::fs::write(d.join(std::ffi::OsStr::from_bytes(b"x\xff")), b"").unwrap();
    let v = answer(
        "files.ls",
        &serde_json::json!({ "path": path_json(&d) }),
        &Default::default(),
    )
    .unwrap();
    assert_eq!(v["order"], serde_json::json!(["\u{0}78ff"]));
    assert_eq!(
        v["up"]["\u{0}78ff"]["name"],
        serde_json::json!({"b16": "78ff"})
    );
    std::fs::remove_dir_all(&d).ok();
}

/// 不带记号问一次那个目录，交回它的记号（探针那一条拿它带着再问）。
fn held_of(d: &std::path::Path) -> serde_json::Value {
    answer(
        "files.ls",
        &serde_json::json!({ "path": d.to_string_lossy() }),
        &Default::default(),
    )
    .expect("ls")["held"]
        .clone()
}

/// `files.stat` · `files.size` 回包里那一格 `size_text` 就是那个数写好的字（`copy_core::size_text`），窗口照抄、不自己格式化。
#[test]
fn stat_and_size_carry_the_size_already_written() {
    let d = f7a_dir("size-text");
    let f = d.join("b.bin");
    std::fs::write(&f, vec![0u8; 3000]).expect("铺文件");
    let stat = answer(
        "files.stat",
        &serde_json::json!({ "path": path_json(&f) }),
        &Default::default(),
    )
    .expect("stat 一个在的文件不该失败");
    assert_eq!(
        stat["size_text"].as_str(),
        Some(copy_core::size_text(3000).as_str()),
        "{stat}"
    );
    let size = answer(
        "files.size",
        &serde_json::json!({ "path": path_json(&d) }),
        &Default::default(),
    )
    .expect("算一个在的目录不该失败");
    let bytes = size["bytes"].as_u64().expect("bytes");
    assert_eq!(
        size["size_text"].as_str(),
        Some(copy_core::size_text(bytes).as_str()),
        "{size}"
    );
    std::fs::remove_dir_all(&d).ok();
}

/// 目录打不开：那一句由这台写好（带目录名与原因词），窗口照画；码照旧分「不在 · 无权限 · 不是目录 · 别的」（窗口只拿它挑出路）。
#[test]
fn a_directory_that_cannot_be_opened_is_said_here_with_its_name_and_reason() {
    let d = f7a_dir("ls-open");
    let file = d.join("plain.txt");
    std::fs::write(&file, b"x").expect("铺文件");
    for (path, code, reason) in [
        (d.join("gone"), "not_found", std::io::ErrorKind::NotFound),
        (file, "not_dir", std::io::ErrorKind::NotADirectory),
    ] {
        let got = answer(
            "files.ls",
            &serde_json::json!({ "path": path_json(&path) }),
            &Default::default(),
        )
        .expect_err("打不开的目录竟然列成了");
        assert_eq!(got.code.as_deref(), Some(code), "{got:?}");
        let name = path.file_name().unwrap().to_str().unwrap();
        let why = copy_core::io_reason(reason);
        assert!(
            got.said.contains(name) && got.said.contains(&why),
            "那一句该带「{name}」与「{why}」：{}",
            got.said
        );
        assert_ne!(
            why,
            copy_core::io_reason(std::io::ErrorKind::Other),
            "{code} 的原因词跟「原因不明」一样"
        );
    }
    std::fs::remove_dir_all(&d).ok();
}

/// `files-ls` 收到相对路径（`~` 展开之后仍不是绝对的）⇒ `bad_args`，不拿后端进程的工作目录去补；
/// 列家目录 ⇒ 头上 `at_home == true`，列别处 ⇒ `false`（窗口「家」那一项亮不亮照它，不自己归一了比）。
#[cfg(unix)]
#[test]
fn ls_refuses_a_relative_path_and_says_whether_it_is_home() {
    let _lock = resident_lock();
    let got = answer(
        "files.ls",
        &serde_json::json!({ "path": "foo" }),
        &Default::default(),
    )
    .expect_err("相对路径竟然列成了（读的是后端工作目录）");
    assert_eq!(got.code.as_deref(), Some("bad_args"), "{got:?}");
    let home = crate::platform::paths::home_dir().expect("测试档的家是沙箱");
    let sub = home.join(format!("ccm-ls-home-{}", std::process::id()));
    std::fs::create_dir_all(&sub).expect("铺家里一个目录");
    let at_home = |p: serde_json::Value| {
        let v = answer(
            "files.ls",
            &serde_json::json!({ "path": p }),
            &Default::default(),
        )
        .expect("列得出");
        v["head"]["info"]["at_home"].as_bool()
    };
    assert_eq!(at_home(path_json(&home)), Some(true));
    assert_eq!(at_home(serde_json::json!("~")), Some(true));
    assert_eq!(at_home(path_json(&sub)), Some(false));
    std::fs::remove_dir_all(&sub).ok();
}

/// 头上 `descending` ＝ 这一屏那一列是不是从大到小（窗口表头的箭头照它画，不自己算）：名称 · 类型第一下 A 在前，
/// 大小 · 时间第一下大的在前，`reverse` 反过来；不说排法 ⇒ 名称那一下。
#[cfg(unix)]
#[test]
fn ls_says_whether_the_sorted_column_runs_high_to_low() {
    let d = f7a_dir("ls-descending");
    std::fs::create_dir_all(&d).expect("铺目录");
    let desc = |sort: serde_json::Value| {
        let mut args = serde_json::json!({ "path": path_json(&d) });
        if !sort.is_null() {
            args["sort"] = sort;
        }
        let v = answer("files.ls", &args, &Default::default()).expect("列得出");
        v["head"]["info"]["descending"].as_bool()
    };
    assert_eq!(
        desc(serde_json::Value::Null),
        Some(false),
        "缺省按名称 A 在前"
    );
    for (by, first) in [
        ("name", false),
        ("type", false),
        ("size", true),
        ("mtime", true),
    ] {
        assert_eq!(
            desc(serde_json::json!({ "by": by })),
            Some(first),
            "{by} 第一下"
        );
        assert_eq!(
            desc(serde_json::json!({ "by": by, "reverse": true })),
            Some(!first),
            "{by} 反过来"
        );
    }
    std::fs::remove_dir_all(&d).ok();
}

/// 头上 `by` ＝ 这一屏实际排的那一列（窗口表头的箭头画在它上面，不照窗口自己记的那一列）：每一列正反都答请求的那一列；
/// 不说排法 ⇒ `name`。
#[cfg(unix)]
#[test]
fn ls_head_names_the_column_it_sorted_by() {
    let d = f7a_dir("ls-by");
    std::fs::create_dir_all(&d).expect("铺目录");
    let by_of = |sort: serde_json::Value| {
        let mut args = serde_json::json!({ "path": path_json(&d) });
        if !sort.is_null() {
            args["sort"] = sort;
        }
        let v = answer("files.ls", &args, &Default::default()).expect("列得出");
        v["head"]["info"]["by"].clone()
    };
    assert_eq!(
        by_of(serde_json::Value::Null),
        serde_json::json!("name"),
        "缺省按名称"
    );
    for by in ["name", "type", "size", "mtime"] {
        for reverse in [false, true] {
            assert_eq!(
                by_of(serde_json::json!({ "by": by, "reverse": reverse })),
                serde_json::json!(by),
                "{by} reverse={reverse}"
            );
        }
    }
    std::fs::remove_dir_all(&d).ok();
}

/// 带上跳段 · `.` 的路径按字面折掉再列：列的那一级、面包屑最后一段（窗口照它换当前目录）、`up` 是同一条路径。
#[cfg(unix)]
#[test]
fn ls_folds_parent_segments_so_the_crumbs_name_the_listed_dir() {
    let d = f7a_dir("ls-dotdot");
    std::fs::create_dir_all(d.join("sub")).expect("铺子目录");
    std::fs::write(d.join("here.txt"), b"x").expect("铺文件");
    let typed = format!("{}/sub/./..", d.to_str().unwrap());
    let v = answer(
        "files.ls",
        &serde_json::json!({ "path": typed }),
        &Default::default(),
    )
    .expect("列得出");
    let crumbs = v["head"]["info"]["crumbs"].as_array().expect("带面包屑");
    assert_eq!(crumbs.last().unwrap()["path"], path_json(&d), "{v}");
    assert_eq!(
        v["head"]["info"]["up"],
        path_json(d.parent().unwrap()),
        "{v}"
    );
    assert!(
        ls_rows(&v).iter().any(|r| r["name"] == "here.txt"),
        "列的不是折完的那一级：{v}"
    );
    std::fs::remove_dir_all(&d).ok();
}

/// 家目录名不是 UTF-8：`files-ls` 的 `~/…` 照字节展开、照实带，列的是盘上真在的那一级，面包屑最后一段是那串原始字节。
#[cfg(unix)]
#[test]
fn ls_expands_a_tilde_under_a_home_that_is_not_utf8_by_its_bytes() {
    use std::os::unix::ffi::OsStrExt;
    let base = f7a_dir("ls-home-bytes");
    let home = base.join(std::ffi::OsStr::from_bytes(b"caf\xe9"));
    std::fs::create_dir_all(home.join("w").join("a")).unwrap();
    let req: w::LsReq = serde_json::from_value(serde_json::json!({ "path": "~/w" })).unwrap();
    let got = ls_now(req, &Default::default(), Some(home.clone()));
    std::fs::remove_dir_all(&base).ok();
    let (head, rows) = got.unwrap_or_else(|e| panic!("非 UTF-8 的家没照字节展开：{e:?}"));
    assert_eq!(
        rows.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(),
        vec!["a"]
    );
    assert_eq!(
        head.crumbs.last().unwrap().path.bytes(),
        raw::path_bytes(&home.join("w")),
        "面包屑最后一段不是展开后的那串原始字节"
    );
}
