//! # 要求住址：`INVARIANTS §42` → `src/doc/IPC-PROTOCOL.md` 的 `bus-list` 节（`live` 要现问 tmux，一次列全部）
//!
//! 核原文：`bus-list` 节逐字「`live` / `ccm_sid` 由后端 **去问 tmux**（一次 `list-sessions` 列全部，不是每个成员探一次）」——
//! 本族判问一次必重探、焐的陈值不外交、全模块只有一处起 tmux。

use super::*;

fn row(name: &str, sid: &str) -> SessionRow {
    SessionRow {
        name: name.to_string(),
        ccm_sid: sid.to_string(),
    }
}

/// ★★ **读快照必须触发更新，拿到的值是「这一刻的」。**
///
/// 🔴 **失效方向：只判「有没有调那个快照函数」。**
/// 那种判据在「`query` 被改成先看缓存」时**照样绿** —— 而那正是这里要挡的那一下。
/// ⇒ 这里的夹具是一个**会变的世界**：探测器第 1 次回 A、第 2 次回 B。
/// 判的是**第二次问到的是 B**，不是「问了」。
#[test]
fn asking_the_snapshot_refreshes_it_so_the_answer_is_from_this_moment() {
    let calls = std::sync::atomic::AtomicUsize::new(0);
    let snap = SessionSnapshot::with_prober(move || {
        let n = calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(vec![row(&format!("world-{n}-cc"), "sid-x")])
    });

    let first = snap.query().expect("第一次问得到");
    assert_eq!(first, vec![row("world-0-cc", "sid-x")]);

    // 世界变了（探测器的下一次回的是另一份）。**没有任何人再调 publish**。
    let second = snap.query().expect("第二次问得到");
    assert_eq!(
        second,
        vec![row("world-1-cc", "sid-x")],
        "第二次问回来的还是第一次那份 —— `query` 退化成了「读缓存」。\n\
             ★ Gate 能读快照判活，**前提**就是「问一次、更新一次」；\n\
               读陈值判活 = 把一个刚死的会话报成活的。"
    );
}

/// ★★ **焐热不等于问过了** —— `publish` 进去的值，`query` 不许交出去。
///
/// 这一条挡的是另一种改法：「`query` 先看有没有人 publish 过，有就直接回」。
/// 它比上一条更隐蔽 —— 有 watcher 在跑的时候那个值**看起来**是新的
/// （watcher 每次观测都焐一遍），于是单测里一切正常，
/// 而 watcher 观测不到（`NoTmux` / `Unobservable`）的那些时刻它就是陈的。
#[test]
fn a_warmed_value_is_never_what_the_query_hands_back() {
    let snap = SessionSnapshot::with_prober(|| Ok(vec![row("probed-cc", "sid-p")]));
    snap.publish(vec![row("warmed-cc", "sid-w")]);
    assert_eq!(snap.peek(), vec![row("warmed-cc", "sid-w")], "焐进去了");
    assert_eq!(
        snap.query().expect("问得到"),
        vec![row("probed-cc", "sid-p")],
        "`query` 把 `publish` 焐进来的那份交了出去 —— 那是陈值。"
    );
    assert_eq!(
        snap.peek(),
        vec![row("probed-cc", "sid-p")],
        "问完之后焐着的那份也该是刚探到的（同一张表，不是两份）"
    );
}

/// ★ `taken_names` 是 `query` 的投影 ⇒ 它同样会触发更新（避让不许拿陈名单）。
#[test]
fn the_taken_name_table_is_also_refreshed_by_the_asking() {
    let calls = std::sync::atomic::AtomicUsize::new(0);
    let snap = SessionSnapshot::with_prober(move || {
        let n = calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok((0..=n).map(|k| row(&format!("p-{k}-cc"), "")).collect())
    });
    assert_eq!(snap.taken_names().expect("问得到").as_slice(), ["p-0-cc"]);
    assert_eq!(
        snap.taken_names().expect("问得到").as_slice(),
        ["p-0-cc", "p-1-cc"],
        "避让拿到的名单是陈的 —— 它会让新会话撞上刚建出来的那个"
    );
}

/// ★ 陈值那个口子（`peek`）**只许测试用** —— 生产段一处都不许调。
///
/// 它是本模块唯一一个「读了不更新」的口，留着是为了让上面两条测得出来。
/// 漏进生产段就等于把 Gate 读快照判活的前提拆了，所以在这里数一遍。
#[test]
fn the_stale_read_door_never_appears_in_production_code() {
    // ⚠ **必须走 `scan_tree!`，不许自己 `read_dir`** —— 裸遍历会让判据在**自己的语料**
    //   里找到自己 ⇒ 恒绿；那条纪律由 monitor 侧 `scanning_guard_registry` 机检。
    // ⚠ 宏自称的「摘掉调用者自己那一份」**在这一处不生效**
    //   （判据由 `#[path]` 挂载 ⇒ `file!()` 是折返路径 ⇒ 后缀比不命中）。
    //   本条不在自己的语料里靠的是**住址**：它住 `tests/backend/common/`，扫的是 `src/backend`。
    let src_dir = guard_core::addr::backend_src_root();
    let mut checked = 0usize;
    let mut hits: Vec<String> = Vec::new();
    for (path, raw) in guard_core::scan_tree!(&src_dir, &["rs"]) {
        checked += 1;
        if reads_the_stale_door(&guard_core::production_code(&raw)) {
            hits.push(
                path.strip_prefix(&src_dir)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/"),
            );
        }
    }
    assert!(
        checked >= 20,
        "只扫到 {checked} 个源文件 —— 遍历坏了，本条在空转"
    );
    assert!(
        hits.is_empty(),
        "这些文件的**生产段**里调了 `.peek()`（快照的陈值口）：{hits:?}\n\
             ★ 陈值只许测试读。生产上要「这一刻」就调 `query()`。"
    );
}

/// 一份生产段调没调快照的陈值口：拿得到快照（点了类型名，或调了进程内那一份 `snapshot()`）又调了 `.peek()`。
/// 只认 `.peek()` 会把字符迭代器 · `Peekable` 的 `peek` 也数进来；拿不到快照的文件调不到它。
fn reads_the_stale_door(code: &str) -> bool {
    code.contains(".peek()") && (code.contains("SessionSnapshot") || code.contains("snapshot()"))
}

/// 量具自检：快照上的 `.peek()` 数得出（经类型名 · 经进程内那一份），迭代器上的不算。
#[test]
fn the_stale_read_count_sees_the_snapshot_and_not_iterators() {
    assert!(reads_the_stale_door(
        "fn f(s: &SessionSnapshot) -> usize { s.peek().len() }"
    ));
    assert!(reads_the_stale_door(
        "fn f() -> usize { crate::host::snapshot().peek().len() }"
    ));
    assert!(!reads_the_stale_door(
        "fn f(l: &str) -> bool { let mut c = l.chars().peekable(); c.peek().is_some() }"
    ));
    assert!(!reads_the_stale_door(
        "fn f(s: &SessionSnapshot) -> usize { s.query().map(|r| r.len()).unwrap_or(0) }"
    ));
}

/// ★★ **这一处起 tmux，`-u` 必须排在子命令之前。**
///
/// `control/sessions/terminals/gate.rs` 那边只有 `display-message` 一处，它那条同名判据只管那一个动词。
/// 为什么这一条只能是「扫源码」、以及它守不住什么，见 `control/sessions/terminals/gate.rs` 同名判据的头注
/// （行为那一半只有对真 tmux 打才看得见，不在 cargo 里）。
///
/// 要求住址：`INVARIANTS §49`（tmux 打印通道必须是 UTF-8，段数下溢出声）。
#[test]
fn the_one_list_sessions_call_asks_for_a_utf8_client_before_the_subcommand() {
    const FLAG_IDENT: &str = "UTF8_CLIENT_FLAG";
    const ARGS_OPEN: &str = ".args([";
    // 探测器住宿主口 tmux 那一形（`host::tmux::list_sessions`，快照只交它造）。
    let prod = guard_core::production_code(include_str!("../../../src/backend/host/tmux.rs"));
    guard_core::assert_no_test_code("host/tmux.rs", &prod);

    let starts = prod.matches("\"list-sessions\"").count();
    assert_eq!(
        starts, 1,
        "`list-sessions` 的处数变了（实得 {starts}，登记 1）—— 它是**唯一**一处\
             「一次列全部会话」的起进程点，多一处就说明快照又被绕开了。"
    );
    let flat: String = prod.chars().filter(|c| !c.is_whitespace()).collect();
    let quoted = "\"list-sessions\"";
    let at = guard_core::find_pinned(&prod, quoted).expect("`list-sessions` 定得了位");
    let open = prod[..at].rfind(ARGS_OPEN).expect("它前面有一个 `.args([`");
    let before = &prod[open + ARGS_OPEN.len()..at];
    assert!(
        !before.contains(']'),
        "`list-sessions` 与它前面那个 `{ARGS_OPEN}` 之间隔着一个右方括号 —— 本条在断言别人的 argv"
    );
    assert!(
        before.contains(FLAG_IDENT),
        "`list-sessions` 那一处没把 `-u` 放在子命令**之前**。\
             放到后面是 rc=1 的响错，而这里不看退出码 ⇒ 会退化成「一个会话都没有」"
    );
    assert!(
        !flat.contains(&format!("{quoted},{FLAG_IDENT}")),
        "`-u` 被放到了子命令后面（`tmux -u ls -u` 同样 rc=1）"
    );
}

/// 一个会话里几个窗格各挂一个 sid：哪一个都认得出它在跑（`ccm --resume` 接回它，而不是另起第二份），名字只占一次。
/// 切行（下溢的行整行丢掉）住探测器那一侧（`host::tmux::session_rows`，判据在 `host/tmux_tests.rs`）。
#[test]
fn a_session_carrying_several_sids_is_running_under_each() {
    let snap =
        SessionSnapshot::with_prober(|| Ok(rows_of("w-cc", pane_sids("sid-b", "sid-a sid-b "))));
    let taken = snap.taken_names().expect("问得到");
    assert_eq!(taken.as_slice(), ["w-cc".to_string()], "名字只占一次");
    assert_eq!(taken.running("sid-a"), Some("w-cc"));
    assert_eq!(taken.running("sid-b"), Some("w-cc"));
}

/// 窗格上挂的值只认会话 id（`cmd_wire::Sid`，全仓一个值域）：没展开的 `#{…}` 字面量 · `_` · `-` 开头都不当 sid。
#[test]
fn only_session_ids_count_as_pane_sids() {
    assert_eq!(
        pane_sids("sid-a", "#{@ccm_sid} a_b -x sid-b "),
        vec!["sid-a".to_string(), "sid-b".to_string()]
    );
}
