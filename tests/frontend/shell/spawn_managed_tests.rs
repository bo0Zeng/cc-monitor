use super::*;

/// 本模块自己的源码（生产段）。
fn me() -> String {
    guard_core::production_code(include_str!(
        "../../../src/frontend/shell/src/spawn_managed.rs"
    ))
}

/// `command` 造的是还没起的那一个：程序就是给的那个，argv 空，交注入的 `ManagedSpawn` 起得出来。
#[cfg(unix)]
#[test]
fn a_built_command_is_unstarted_and_starts_through_the_injected_spawn() {
    let mut cmd = command("true");
    assert_eq!(cmd.get_program(), "true");
    assert_eq!(cmd.get_args().count(), 0);
    let spawn = managed_spawner(
        ConsolePolicy::Hidden,
        Lifetime::JobKillOnClose,
        StderrSink::Null,
    );
    let mut child = spawn(&mut cmd).expect("起得来");
    assert!(child.wait().expect("收尸").success());
}

/// ★★ **三个策略一个都不许有 `Default`。**
///
/// 这是整件事的**承重墙**：有 `Default` 的那一刻，「每个落点被迫回答三个问题」
/// 就退化成「不写就按某个人当年的顺手值来」—— 而那条 BUG
/// 正是「某个人当年的顺手值」。
///
/// ⚠ 它认的是源码形态（`derive(... Default ...)` 与 `impl Default for`），
/// 挡得住顺手加一个，挡不住换个名字绕过去。**比没有强，别读成证明。**
#[test]
fn the_three_policies_have_no_default() {
    let src = me();
    let d = format!("{}efault", "D");
    for ty in ["ConsolePolicy", "Lifetime", "StderrSink"] {
        let bad = format!("impl {d} for {ty}");
        assert!(
            !src.contains(&bad),
            "`{ty}` 有了 `{d}` 实现 —— 那三个必填参数当场变成「不写也行」，\n\
                 而本模块存在的全部理由就是让那件事**表达不出来**。"
        );
    }
    // `derive` 那一半：本模块生产段里的 derive 列表一个 `Default` 都不许有。
    for line in src.lines().filter(|l| l.contains("derive(")) {
        assert!(
            !line.contains(&d),
            "本模块的 derive 里出现了 `{d}`：{line}\n\
                 ⚠ 三个策略枚举共用这一条 —— 它们的 derive 列表逐字是\
                 `Debug, Clone, Copy, PartialEq, Eq`。"
        );
    }
}

/// ★ **反向自检**：上一条是「什么都没找到」型断言，它零命中地绿可能只是因为
/// 剥法把整份源码剥空了。这里钉住剥完之后那三个枚举**还在**。
#[test]
fn the_no_default_guard_is_actually_looking_at_the_enums() {
    let src = me();
    for ty in ["ConsolePolicy", "Lifetime", "StderrSink"] {
        assert!(
            src.contains(&format!("pub enum {ty}")),
            "剥完生产段之后找不到 `pub enum {ty}` —— 上一条此刻在空转"
        );
    }
    assert!(
        src.contains("derive("),
        "剥完之后一个 `derive(` 都没有 —— 上一条的第二半在空转"
    );
}

/// ★★★ **唯一出口这件事本身要有人数。**
///
/// # 它守什么
///
/// 全树生产段里，「真正起一个进程那一下」与「三条策略的平台原语」
/// **只许出现在本模块**。人群从源码派生（默认拒绝），不是手写清单。
///
/// # 为什么不是「数 `Command::new(` 」
///
/// `Command::new(` 是**装东西**那一下（argv / env / cwd 各落点自己的事），
/// 数它只会逼出一个什么都往里传的上帝函数。
/// 真正会出错的是**收尾那一下**：`.spawn()` / `.output()` / `.status()`
/// 以及三条平台原语。⇒ 人群锚在那儿。
/// 「谁在起进程」由 `src/frontend/clippy.toml` 起进程那一组管（只许经 `spawn_managed` 起；本条不替它）。
///
/// # ⚠ `build.rs` 刻意不在人群里
///
/// 它跑在**构建期**、在开发者机器上，那三个问题
/// （窗口 / 随谁死 / 错误往哪去）对它一个都不成立：没有 GUI 宿主可弹窗，
/// 没有 monitor 进程可随，错误就该打到 `cargo` 的 stderr 上。
/// ⇒ 它在 `SPAWNS` 里申报、但**不进这个出口**。这一格是刻意的，不是漏了。
#[test]
fn the_spawn_verbs_and_platform_primitives_live_only_here() {
    /// 「真正起一个进程那一下」＋三条平台原语。**无条件**：这几个点调用
    /// 在本仓只可能长在 `Command` 上。
    const VERBS: &[&str] = &[
        ".spawn()",
        ".creation_flags(",
        ".process_group(",
        ".kill_on_drop(",
    ];
    // `.output()` / `.status()` 不在这里：它们只长在一个 `Command` 上，而壳里 `Command` 只经
    // `spawn_managed::command` 造（`clippy.toml` 起进程那一组），交出去的那一个由注入的 `ManagedSpawn` 起。
    // 🔴 **排掉的是谁、为什么 —— 明写。**
    //
    // 排掉 `src/frontend/shell/src/spawn_managed.rs`：它**就是**那个唯一出口，
    // 那四个动词（`.spawn()` / `.creation_flags(` / `.process_group(` / `.kill_on_drop(`）
    // 按设计只许出现在它里面。人群是「**绕开**这个出口的地方」，本来就不含它自己。
    //
    // 上一版靠 `scan_tree!` 的 `file!()` 自摘 —— 当年本条住在 `spawn_managed.rs` 的
    // `#[cfg(test)]` 段里，「摘掉调用者」恰好等于「摘掉那个唯一出口」。剖分之后
    // `file!()` 指向本测试文件，那一刀**整个落空** ⇒ 唯一出口自己被报成违例，
    // 而报文教人「把 `cmd.spawn()` 换成 `spawn_managed_cmd(..)`」——**在它自己的实现里**。
    // ⇒ 换成明写的排除（摘不到它，`scan_tree_excluding` 当场红）。
    let files = guard_core::scan_tree_excluding(
        &guard_core::addr::shell_src_root(),
        &["rs"],
        // 出口的平台那一半（`.creation_flags(` · `.process_group(`）住 `platform/spawn.rs`：同一个出口的下半截，一起排掉。
        &[
            "src/frontend/shell/src/spawn_managed.rs",
            "src/frontend/shell/src/platform/spawn.rs",
        ],
    );
    let mut offenders: Vec<String> = Vec::new();
    let mut scanned = 0usize;
    for (path, raw) in &files {
        let prod = guard_core::production_code(raw);
        scanned += prod.len();
        for v in VERBS {
            if prod.contains(v) {
                offenders.push(format!("  {}: `{v}`", path.display()));
            }
        }
    }
    assert!(
        scanned > 100_000,
        "剥掉测试段后只剩 {scanned} 字节可扫 —— 这条会零命中地绿"
    );
    assert!(
        offenders.is_empty(),
        "这些地方绕开了 `spawn_managed` 这个唯一出口：\n{}\n\n\
             ★：起子进程的三个问题（要不要窗口 · 要不要随我死 · \
             错误往哪去）**必须在编译期各自回答一遍**。\n\
             ⇒ 改经 `crate::spawn_managed::spawn_managed_with(程序, …, |cmd| {{ … }})`，\
             三个策略照实写；`backend/` 那一半收注入参数（`ManagedSpawn`），不许自己认平台。\n\
             ⚠ 别在落点上直接写 `creation_flags` / `process_group` / `kill_on_drop` —— \
             那正是「同一形状出现三次」的来路。",
        offenders.join("\n")
    );
}

/// ★ **上一条的阴性对照**：那六个词不是瞎的 —— 本模块自己的生产段必须全都命中。
///
/// ⚠ 没有这一条的话，把 `VERBS` 写错一个字母（或者剥法哪天把整份源码剥空）
/// 会让主判据**零命中地绿**，而「唯一出口」这件事悄悄一个人都不数了。
#[test]
fn the_exit_itself_still_contains_every_verb_it_forbids_elsewhere() {
    // 出口 = 本模块 ＋ 它的平台那一半（`platform/spawn.rs`）；两份合起来必须三个词全在。
    let src = me()
        + &guard_core::production_code(include_str!(
            "../../../src/frontend/shell/src/platform/spawn.rs"
        ));
    // ⚠ 两条平台原语各自在 `#[cfg]` 里 —— 剥生产段不剥 `cfg`，所以两边都看得到。
    // `.kill_on_drop(` 不在这里：出口只剩同步那一侧（tokio 的 `Child` 才有它），出口里也一处没有；
    //   它留在主判据的 `VERBS` 里，别处写了照样红。
    for v in [".spawn()", ".creation_flags(", ".process_group("] {
        assert!(
            src.contains(v),
            "本模块自己的生产段里找不到 `{v}` —— 要么它搬走了（那主判据该换住址），\
                 要么剥法坏了（那主判据此刻在空转）"
        );
    }
}

/// `Captured`：子进程写的 stderr 由调用方读得回；`Null`：没有那根管子、照样等得完。
#[cfg(unix)]
#[test]
fn captured_stderr_reads_back_and_null_has_none() {
    use std::io::Read;
    let run = |sink: StderrSink| {
        spawn_managed_with(
            "sh",
            ConsolePolicy::Hidden,
            Lifetime::JobKillOnClose,
            sink,
            |c| {
                c.args(["-c", "printf boom >&2"]);
            },
        )
        .expect("起得来")
    };
    let mut captured = run(StderrSink::Captured);
    let mut said = String::new();
    captured
        .stderr
        .take()
        .expect("Captured 交出 stderr 那根管子")
        .read_to_string(&mut said)
        .expect("读 stderr");
    assert!(captured.wait().expect("收尸").success());
    assert_eq!(said, "boom");
    let mut null = run(StderrSink::Null);
    assert!(null.stderr.is_none(), "Null 不该留一根管子");
    assert!(null.wait().expect("收尸").success());
}

/// POSIX 上 `Detached` 的子进程自成进程组（pgid ＝ 它自己的 pid），`JobKillOnClose` 跟着 monitor 的进程组。
/// 读 `/proc/<pid>/stat` 第 5 格；子进程等在 stdin 上，读完关 stdin 让它退。
#[cfg(target_os = "linux")]
#[test]
fn detached_children_lead_their_own_process_group() {
    let pgid_of = |lifetime: Lifetime| {
        let mut child = spawn_managed_with(
            "sh",
            ConsolePolicy::Hidden,
            lifetime,
            StderrSink::Null,
            |c| {
                c.args(["-c", "read _"]).stdin(std::process::Stdio::piped());
            },
        )
        .expect("起得来");
        let pid = child.id();
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).expect("读 stat");
        drop(child.stdin.take());
        assert!(child.wait().is_ok());
        // `pid (comm) state ppid pgrp …`：comm 可带空格，从最后一个 `)` 之后数。
        let after = &stat[stat.rfind(')').expect("comm 收尾") + 1..];
        let pgrp: u32 = after
            .split_whitespace()
            .nth(2)
            .expect("pgrp 那一格")
            .parse()
            .expect("pgrp 是数");
        (pid, pgrp)
    };
    let (pid, pgrp) = pgid_of(Lifetime::Detached);
    assert_eq!(pgrp, pid, "Detached 没有自成进程组");
    let (pid, pgrp) = pgid_of(Lifetime::JobKillOnClose);
    assert_ne!(pgrp, pid, "JobKillOnClose 不该另起进程组");
}
