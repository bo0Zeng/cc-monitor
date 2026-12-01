//! **后端建自家目录的那一个函数** —— 判据。
//!
//! 守的要求（住址）：「建自家目录收成一个小函数，五处（`exit_policy` · `asset_catalog` · `relay/door` · 远端 SFTP 部署建目录 ·
//! `local_backend.rs` 释放目录）都走它（0700、已存在不动），判据：生产段建 `~/.cc-monitor` 的调用点 == 那个函数一处（两向，带正控）」；
//! RK1 报备 §5.4（首建按 umask）。设计与读数住 §6。
//!
//! | # | 判据 | 形状 |
//! |---|---|---|
//! | O1 | 新建 ⇒ 0700；已在的 0755 ⇒ 仍 0755；父目录不在 ⇒ 照实报错（住 `platform/fs/own_tests.rs`，跟着那个函数） | 真目录，两向 |
//! | O2 | 后端生产段**每一处建目录**（`fs::create_dir` · `create_dir_all` · `DirBuilder` · SFTP `.create_dir(`）的所在 (文件, 函数) 集合 == 登记表；登记表里建「后端自家目录」的那一格 == {`platform/fs/own.rs::create_dir_private`（`Own::ensure_dir` 的本体） · 远端 `ssh-dial/sftp.rs::make_dir`} | 两向相等 ＋ 正控（合成语料里多一处 `create_dir` 必被认出） |
//! | O3 | 七个调用方（六份第四层 ＋ 暂存区；凭据与历史注解那一层就是数据目录 `~/.cc-monitor`）各经它恰好一处；远端那一处用的是同一个权限位常量 | 文本 |

/// 一处建目录的调用：(文件, 所在函数)。
fn dir_creations(rel: &str, prod: &str) -> Vec<(String, String)> {
    let needles = [
        "fs::create_dir(",
        "fs::create_dir_all(",
        "fs::DirBuilder::new(",
        ".create_dir(",
        // 文件管理面经句柄建（`Face::make_dir`）：用户目录那几处都是这一形。
        "face.make_dir(",
        // 只给本人地建那一下的建法住 `platform-core`（monitor 同一份）：调它那一处也是一处建目录。
        "platform_core::dir::private_dir",
    ];
    let mut out = Vec::new();
    let mut cur = String::new();
    for line in prod.lines() {
        let t = line.trim_start();
        for kw in [
            "pub(crate) async fn ",
            "pub async fn ",
            "pub(crate) fn ",
            "pub fn ",
            "async fn ",
            "fn ",
        ] {
            if let Some(rest) = t.strip_prefix(kw) {
                cur = rest
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
                break;
            }
        }
        if needles.iter().any(|n| line.contains(n)) {
            out.push((rel.to_string(), cur.clone()));
        }
    }
    out
}

/// 登记表：`(文件, 函数, 建的是什么)`。第三列恰为 [`OWN_HOME`] 的那几行 = 建后端自家目录的地方。
const OWN_HOME: &str = "后端自家目录";
const DIR_CREATORS: &[(&str, &str, &str)] = &[
    ("platform/fs/own.rs", "create_dir_private", OWN_HOME),
    ("ssh-dial/sftp.rs", "make_dir", OWN_HOME),
    // 订阅号续期锁（+1）：与那个号自己的 claude 同一套 `mkdir` 锁（配置目录里那一把 · 旁边那一把），建成即持有、续完即删（`make` 建；过期的那把删了重建也走它）。
    (
        "platform/fs/own.rs",
        "make_lock",
        "续期锁目录（订阅号凭据窄句柄 `AccountCreds`：那个号的配置目录里外各一把，claude 自己续期时拿的同一套）",
    ),
    (
        "platform/fs/face.rs",
        "make_dir",
        "文件管理面建一层目录的本体（`Face::make_dir`；下面几处用户的目录都经它）",
    ),
    (
        "files/write.rs",
        "make_dir",
        "用户的目录（`files-mkdir`，文件管理写面）",
    ),
    (
        "files/write.rs",
        "make_parents",
        "用户的目录（`Door::put` 显式要了父目录）",
    ),
    // 〔W5-FILES 与 HX1 合并〕复制目录的执行趟逐条建目录（`files-copy` 的 `recursive: true`）。
    //   HX1 立本表时它还在另一棵树上 ⇒ 两边各自绿、合起来才红，按实数 +1。
    (
        "files/write.rs",
        "copy_planned",
        "用户的目录（`files-copy` 复制目录，逐条建）",
    ),
    // 聊天附件两处 +2：会话工作目录下的 `.ccm-attach/` 与它里面一份一个的编号目录（用户工作目录里，不是 `~/.cc-monitor` 一族）。
    (
        "files/commit/session_attachment.rs",
        "ensure_root",
        "会话工作目录下的附件目录 `.ccm-attach/`（`session-attachment-commit`，不在才建）",
    ),
    (
        "files/commit/session_attachment.rs",
        "mint",
        "附件目录里一份一个的编号目录（`session-attachment-commit`）",
    ),
    // 传输落点是本机（`transfer-copy` 的本机那一端）+1：用户的目录，经 `Face::make_dir`。
    (
        "control/files/transfer_copy.rs",
        "mkdir",
        "用户的目录（`transfer-copy` 落点是本机时逐层建）",
    ),
    // 解压两处，按实数 +2：都是用户的目录，不是 `~/.cc-monitor` 一族。
    (
        "files/extract.rs",
        "extract_with",
        "用户的目录（`files-extract` 的落点目录：解到的那个新目录，不在才建）",
    ),
    (
        "files/extract.rs",
        "land_dir",
        "用户的目录（`files-extract` 包里的目录，逐条建）",
    ),
    // `history/history_annotations.rs::lock_for_write` 那一行（数据目录那一层）也摘了 −1：
    //   数据目录默认就是 `~/.cc-monitor` ⇒ 改走 `Own::ensure_dir`（进 O3 的调用方表）。
    // `accounts/relay/file_face.rs::write_at` 那一行（凭据文件那一层）摘了 −1：
    //   凭据文件住数据目录根上 ＝ `~/.cc-monitor` 本身 ⇒ 改走 `Own::ensure_dir`（进 O3 的调用方表）。
];

#[test]
fn o2_every_dir_creation_is_registered_and_only_the_helper_builds_our_home() {
    let root = guard_core::addr::backend_src_root();
    let mut found: Vec<(String, String)> = Vec::new();
    let mut scanned = 0usize;
    for (path, src) in guard_core::scan_tree_excluding(&root, &["rs"], &[]) {
        let rel = guard_core::module_address(&root, &path);
        scanned += 1;
        let prod = guard_core::addr::production_side_of(&path, &src);
        found.extend(dir_creations(&rel, &prod));
    }
    assert!(scanned >= 60, "只扫到 {scanned} 份 —— 遍历坏了");
    found.sort();
    found.dedup();
    let mut want: Vec<(String, String)> = DIR_CREATORS
        .iter()
        .map(|(f, n, _)| ((*f).to_string(), (*n).to_string()))
        .collect();
    want.sort();
    assert_eq!(
        found, want,
        "后端生产段建目录的地方与登记表对不上 —— 新长出来的那一处若建的是 `~/.cc-monitor` 一族，改走 `Own::ensure_dir`"
    );
    let home: Vec<&str> = DIR_CREATORS
        .iter()
        .filter(|(_, _, what)| *what == OWN_HOME)
        .map(|(f, n, _)| if *f == "platform/fs/own.rs" { *n } else { *f })
        .collect();
    assert_eq!(
        home,
        vec!["create_dir_private", "ssh-dial/sftp.rs"],
        "建后端自家目录的只该是那个函数（本机）＋ 远端部署那一处"
    );
    // 正控：数法认得出合成语料里多出来的一处。
    let planted = dir_creations(
        "x.rs",
        "fn sneaky() {\n    std::fs::create_dir(p).ok();\n}\n",
    );
    assert_eq!(planted, vec![("x.rs".to_string(), "sneaky".to_string())]);
}

/// 搬上 `Own` 的那几份（第二刀逐份搬，搬一份挪一行）。
const MOVED_TO_OWN: &[&str] = &[
    "assets/asset_catalog.rs",
    "control/machines/skill_ledger.rs",
    "history/history_annotations.rs",
    "control/sessions/launch/exit_policy.rs",
    "relay/key.rs",
    "accounts/relay/file_face.rs",
];

#[test]
fn o3_the_five_callers_go_through_it_and_the_remote_one_shares_the_mode() {
    // 按模块住址取（人群里的兄弟包认作 `<包名>/<文件>`：拨号核心住 `src/comms/ssh-dial`）。
    let root = guard_core::addr::backend_src_root();
    let tree: std::collections::BTreeMap<String, String> =
        guard_core::scan_tree_excluding(&root, &["rs"], &[])
            .into_iter()
            .map(|(path, text)| (guard_core::module_address(&root, &path), text))
            .collect();
    let src = |p: &str| {
        guard_core::production_code(
            tree.get(p)
                .unwrap_or_else(|| panic!("后端源码人群里没有 `{p}`")),
        )
    };
    // 暂存区那两层：经文件管理面句柄那一个自家目录方法（`Face::own_dir`，本体同 `Own::own_dir` 那一个函数），恰好一处。
    assert_eq!(
        src("common/staging.rs").matches("face.own_dir(").count(),
        1,
        "暂存区建目录不是经 `Face::own_dir` 恰好一处"
    );
    assert!(
        src("platform/fs/face.rs").contains("super::own::own_dir("),
        "`Face::own_dir` 的本体不是自家目录那一个函数了"
    );
    // 已搬上 `Own` 的（只读只读护栏第二刀逐份搬）：建那一层经 `Own::ensure_dir` 恰好一处。
    for f in MOVED_TO_OWN {
        assert_eq!(
            src(f).matches(".ensure_dir(").count(),
            1,
            "{f} 建自家目录不是经 `Own::ensure_dir` 恰好一处"
        );
    }
    // 远端那一份住拨号核心（手机同一份）：建目录的权限位是宿主交进去的那一个，本后端交的就是 `PRIVATE_DIR_MODE`。
    guard_core::find_pinned(&src("ssh-dial/sftp.rs"), "permissions: Some(dir_mode)")
        .expect("远端部署建目录没用宿主交进来的那个权限位");
    guard_core::find_pinned(
        &src("dial/mod.rs"),
        "dir_mode: crate::common::own_dir::PRIVATE_DIR_MODE,",
    )
    .expect("本后端交给拨号核心的建目录权限位不是 own_dir 那一个");
    // 手机那一份（`mobcore`）装的也是部署那一种，权限位与本后端交的同值（它够不着本 crate，常量自写一份，这里钉相等）。
    let phone = guard_core::production_code(
        &std::fs::read_to_string(
            guard_core::addr::backend_src_root().join("../mobile/core-rs/rust/lib.rs"),
        )
        .expect("读手机核心"),
    );
    guard_core::find_pinned(
        &phone,
        &format!(
            "const DEPLOY_DIR_MODE: u32 = 0o{:o};",
            crate::common::own_dir::PRIVATE_DIR_MODE
        ),
    )
    .expect("手机核心交给拨号核心的建目录权限位与本后端的不同值");
    guard_core::find_pinned(&phone, "files: WriteRules::Deploy {")
        .expect("手机核心装的写规矩不是部署那一种");
}
