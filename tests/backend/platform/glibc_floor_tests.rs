//! 链得起的 glibc 下限：后端不直接调 glibc 2.29 以后才加的函数。
//!
//! 编译机里最老的一台是 glibc 2.28（Rocky 8）。std 里用到较新函数的几处是弱引用（那台没有就退回裸系统调用），
//! 弱的未定义符号链接器放行；我们的代码只要直接调一处同名函数，那个符号就成了强的未定义，连 std 那几处一起
//! ⇒ 老 glibc 上一链就失败（报错还点名在 std 里，看不出是谁）。这类函数经 `libc::syscall(libc::SYS_…)`。
//! 人群：`src/backend` · `src/common` · `src/comms` 的 `.rs`（剥掉块注释与行注释）。
//! 本文件住 `tests/`，靠住址不在人群里（扫的三棵树都在 `src/` 底下）。手机那一份（`src/mobile/core-rs`）跑在 bionic 上，不扫；依赖的第三方包不扫。
//! 认不出的写法：`use libc::{` 换行后单列名字 · `use libc::*` 后裸调 · `use libc as …`。

/// glibc 2.29 及以后才加进来的函数（x86_64 的符号版本），只列 `libc` 包里有、后端用得着的那几族。
const NEWER_THAN_2_28: &[(&str, &str)] = &[
    ("getcpu", "2.29"),
    ("posix_spawn_file_actions_addchdir_np", "2.29"),
    ("posix_spawn_file_actions_addfchdir_np", "2.29"),
    ("gettid", "2.30"),
    ("tgkill", "2.30"),
    ("sigabbrev_np", "2.32"),
    ("sigdescr_np", "2.32"),
    ("strerrorname_np", "2.32"),
    ("strerrordesc_np", "2.32"),
    ("pthread_attr_getsigmask_np", "2.32"),
    ("pthread_attr_setsigmask_np", "2.32"),
    ("mallinfo2", "2.33"),
    ("close_range", "2.34"),
    ("closefrom", "2.34"),
    ("execveat", "2.34"),
    ("posix_spawn_file_actions_addclosefrom_np", "2.34"),
    ("epoll_pwait2", "2.35"),
    ("pidfd_open", "2.36"),
    ("pidfd_send_signal", "2.36"),
    ("pidfd_getfd", "2.36"),
    ("process_madvise", "2.36"),
    ("process_mrelease", "2.36"),
    ("arc4random", "2.36"),
    ("arc4random_buf", "2.36"),
    ("arc4random_uniform", "2.36"),
    ("fsopen", "2.36"),
    ("fsmount", "2.36"),
    ("fsconfig", "2.36"),
    ("fspick", "2.36"),
    ("move_mount", "2.36"),
    ("open_tree", "2.36"),
    ("mount_setattr", "2.36"),
    ("pidfd_spawn", "2.39"),
    ("pidfd_spawnp", "2.39"),
    ("pidfd_getpid", "2.39"),
    ("sched_setattr", "2.41"),
    ("sched_getattr", "2.41"),
];

/// 一份源码（先剥块注释与行注释，行数不变）里经 `libc` 提到的表里的名字：`libc::<名>`，
/// 或 `use libc…` 那一行里的 `<名>`（都按整词认）。交回（行号，名字）。
fn newer_glibc_names_in(src: &str) -> Vec<(usize, &'static str)> {
    let code = guard_core::strip_trailing_comments(&guard_core::strip_block_comments(src));
    let mut out = Vec::new();
    for (n, line) in code.lines().enumerate() {
        let imports = guard_core::contains_word(line, "use libc");
        for (name, _) in NEWER_THAN_2_28 {
            let hit = guard_core::contains_word(line, &format!("libc::{name}"))
                || (imports && guard_core::contains_word(line, name));
            if hit {
                out.push((n + 1, *name));
            }
        }
    }
    out
}

#[test]
fn the_backend_calls_no_glibc_function_newer_than_2_28() {
    let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("仓里的 src 目录");
    let mut files = Vec::new();
    for sub in ["backend", "common", "comms"] {
        files.extend(guard_core::scan_tree!(&src.join(sub), &["rs"]));
    }
    // 后端的人群已顺 manifest 带上 comms 的几个包，单扫 comms 是为了收那以外的；同一份只留一次，命中不报两遍。
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files.dedup_by(|a, b| a.0 == b.0);
    // 反空真：人群里得有 `platform/proc.rs`。
    assert!(
        files
            .iter()
            .any(|(f, _)| f.ends_with("backend/platform/proc.rs")),
        "人群里没有 platform/proc.rs：扫的目录不对（{}）",
        src.display()
    );
    let mut hits = Vec::new();
    for (f, text) in &files {
        for (n, name) in newer_glibc_names_in(text) {
            let since = NEWER_THAN_2_28
                .iter()
                .find(|(x, _)| *x == name)
                .map_or("", |(_, v)| v);
            hits.push(format!("{}:{n}：{name}（glibc {since}）", f.display()));
        }
    }
    assert!(
        hits.is_empty(),
        "直接调了 glibc 2.28 没有的函数（老 glibc 的编译机上链不起来；改经 `libc::syscall(libc::SYS_…)`）：\n{}",
        hits.join("\n")
    );
}

/// 认名字那一刀：`libc::<名>` 与 `use libc::{…}` 认、报对行号；行注释 · 块注释里的 · `SYS_<名>` ·
/// 不经 `libc` 的 · 只是前缀同名的不认。
#[test]
fn the_glibc_floor_scan_sees_calls_not_comments() {
    let names = |src: &str| -> Vec<&str> {
        newer_glibc_names_in(src)
            .into_iter()
            .map(|(_, n)| n)
            .collect()
    };
    assert_eq!(
        newer_glibc_names_in("fn f() {}\nlet t = libc::gettid();"),
        [(2, "gettid")]
    );
    assert_eq!(names("use libc::{close_range, getpid};"), ["close_range"]);
    assert!(names("// libc::gettid() 只在 2.30 以后").is_empty());
    assert!(names("let a = 1; // libc::gettid()").is_empty());
    assert!(names("/* libc::gettid() */").is_empty());
    assert!(names("nix::unistd::gettid()").is_empty());
    assert!(names("libc::syscall(libc::SYS_gettid)").is_empty());
    assert!(names("libc::closefrom_like(3)").is_empty());
}
