//! cmd-wire 按功能分文件夹：根上只剩公共的那些 —— 根上的 `.rs` 与不是功能名的文件夹，合起来与 [`PUBLIC`]
//! （逐行带理由）两向相等；别的文件夹都是 `FEATURES` 里的名字。`tests/common/cmd-wire/` 底下的文件夹只许是功能名，
//! 或 PUBLIC 里登了、src 根上是文件夹的那几个（测试照 src 镜像）。功能里的子块是功能文件夹里的子文件夹，这里只管根上那一层。

use crate::stream::inbound::registry::FEATURES;
use std::collections::BTreeSet;
use std::path::Path;

/// cmd-wire 根上留着的公共（删掉任何一个功能它都还要在）：`(文件名去掉 .rs，或文件夹名, 为什么)`。
const PUBLIC: &[(&str, &str)] = &[
    ("lib", "包根：只声明模块与几样协议级常量"),
    ("agent", "线上一家 agent 的名字，各功能都带"),
    ("attach", "接常驻流那一段握手（attach 行 · 回话），协议级"),
    ("b64", "base64 的唯一一份，后端 CLI · 出网口 · 壳都调"),
    ("board", "终端与监控两张名单的线上形，几个功能的行拼在一起"),
    ("call", "命令身份与 `calls!` 表，所有功能的命令都登在这里"),
    ("cells", "成品格的两种标记类型（写好的字 · 语气）"),
    ("diagnostics", "日志页复制诊断那一段，不属于哪个功能"),
    (
        "dot_look",
        "状态点形色表：会话点与机器点共用，两端照生成物画",
    ),
    ("failed", "交出去的那一形失败，全仓一份"),
    ("fingerprint", "形状指纹的算法"),
    ("fnv", "FNV-1a 的唯一一份"),
    ("frame", "后端发给客户端的帧"),
    ("frame_shapes", "每种帧的形状指纹（生成）"),
    ("front", "切到终端那几型，壳与几个出口共用"),
    ("keys", "xterm 键码的唯一一张表，后端与手机都用"),
    ("live", "活卡帧的线上形，帧级"),
    (
        "machine",
        "「这一趟问的是哪台」：公共的钥匙（R5，本机也是一台）",
    ),
    ("open", "起会话的入参，账号 · 轮换 · 分叉都往里填"),
    ("phone", "手机核心与 Kotlin 之间那一层"),
    ("plugin", "插件接口的线上形状（文件夹）：协议级，各插件共用"),
    ("resync", "手动对齐，协议级"),
    (
        "shapes",
        "生成的形状表（文件夹）：一个功能一份，`mod.rs` 拼成全表，整份是公共的拼表",
    ),
    ("sid", "会话 id 的值域"),
    ("sync", "带键集合的同步形，几个功能的清单都用"),
];

/// 一层目录：`.rs` 的名字（去掉后缀）与子文件夹名。
struct Level {
    files: BTreeSet<String>,
    dirs: BTreeSet<String>,
}

/// 照仓里的 `.rs` 现算那一层：直接住在 `dir` 底下的算文件，住得更深的取它头一段算文件夹。
fn level(dir: &Path) -> Level {
    let mut out = Level {
        files: BTreeSet::new(),
        dirs: BTreeSet::new(),
    };
    for (f, _) in guard_core::scan_tree!(dir, &["rs"]) {
        let rel = f.strip_prefix(dir).expect("在那一层底下");
        let mut parts = rel
            .components()
            .map(|c| c.as_os_str().to_string_lossy().to_string());
        let head = parts.next().expect("至少一段");
        if parts.next().is_some() {
            out.dirs.insert(head);
        } else if let Some(stem) = head.strip_suffix(".rs") {
            out.files.insert(stem.to_string());
        }
    }
    out
}

/// 对不上的每一处，一处一句。
fn misplaced(src: &Level, tests: &Level, features: &BTreeSet<String>) -> Vec<String> {
    let public: BTreeSet<String> = PUBLIC.iter().map(|(n, _)| n.to_string()).collect();
    let mut root: BTreeSet<String> = src.files.clone();
    root.extend(src.dirs.iter().filter(|d| !features.contains(*d)).cloned());
    let mut out = Vec::new();
    for f in root.difference(&public) {
        out.push(format!(
            "根上的 `{f}` 没登在 PUBLIC：属于哪个功能就挪进那个功能文件夹，真是公共的登一行写为什么"
        ));
    }
    for f in public.difference(&root) {
        out.push(format!("PUBLIC 登了 `{f}`，根上没有：删掉那一行"));
    }
    let public_dirs: BTreeSet<String> = src.dirs.intersection(&public).cloned().collect();
    for d in tests
        .dirs
        .iter()
        .filter(|d| !features.contains(*d) && !public_dirs.contains(*d))
    {
        out.push(format!(
            "`tests/common/cmd-wire/{d}/` 不是功能名、也不是 PUBLIC 里的文件夹：测试照 src 镜像"
        ));
    }
    out
}

#[test]
fn cmd_wire_root_holds_only_the_public_parts() {
    let root = guard_core::addr::repo_root();
    let src = level(&root.join("src/common/cmd-wire/src"));
    let tests = level(&root.join("tests/common/cmd-wire"));
    let features = FEATURES.iter().map(|f| f.name.to_string()).collect();
    let bad = misplaced(&src, &tests, &features);
    assert!(
        bad.is_empty(),
        "cmd-wire 没照功能分好：\n{}",
        bad.join("\n")
    );
}

#[test]
fn the_layout_check_catches_each_misplacement() {
    let set = |xs: &[&str]| xs.iter().map(|x| x.to_string()).collect::<BTreeSet<_>>();
    let features = set(&["sessions", "files"]);
    let names: Vec<&str> = PUBLIC.iter().map(|(n, _)| *n).collect();
    let good = || {
        let mut l = Level {
            files: set(&names),
            dirs: set(&["sessions", "files", "shapes"]),
        };
        l.files.remove("shapes");
        l
    };
    let tests_ok = Level {
        files: set(&["frame_tests"]),
        dirs: set(&["files"]),
    };
    assert!(misplaced(&good(), &tests_ok, &features).is_empty());

    let mut extra = good();
    extra.files.insert("session".into());
    assert_eq!(
        misplaced(&extra, &tests_ok, &features).len(),
        1,
        "根上多一份功能文件"
    );

    let mut missing = good();
    missing.files.remove("frame");
    assert_eq!(
        misplaced(&missing, &tests_ok, &features).len(),
        1,
        "登了没有"
    );

    let mut odd_dir = good();
    odd_dir.dirs.insert("nope".into());
    assert_eq!(
        misplaced(&odd_dir, &tests_ok, &features).len(),
        1,
        "不是功能名的文件夹"
    );

    let odd_tests = Level {
        files: BTreeSet::new(),
        dirs: set(&["nope"]),
    };
    assert_eq!(
        misplaced(&good(), &odd_tests, &features).len(),
        1,
        "测试底下不是功能名的文件夹"
    );

    let public_dir_tests = Level {
        files: BTreeSet::new(),
        dirs: set(&["files", "shapes"]),
    };
    assert!(
        misplaced(&good(), &public_dir_tests, &features).is_empty(),
        "测试底下镜像 PUBLIC 里登了的文件夹照放"
    );

    let public_file_tests = Level {
        files: BTreeSet::new(),
        dirs: set(&["frame"]),
    };
    assert_eq!(
        misplaced(&good(), &public_file_tests, &features).len(),
        1,
        "PUBLIC 登的是文件、src 里没有那个文件夹：测试底下不许有同名文件夹"
    );
}
