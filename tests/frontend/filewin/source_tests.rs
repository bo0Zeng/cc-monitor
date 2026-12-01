use super::*;

/// 一份 `files-ls` 回包（JSON）先按回包类型解（`ask_typed` 那一步），再换进一份空的手上那一份、摊成一屏：两步任一不过都是报错。
fn rows_from_ls_data(d: &serde_json::Value) -> Result<(Vec<Listed>, Cut), String> {
    reply_of::<cmd_wire::files::LsReq>(d.clone())
        .map(|p| {
            let mut h = Shown::default();
            h.apply(p);
            screen_of(&h)
        })
        .map_err(|_| copy_text("reason.content.unparsable", &[]))
}

/// 不带记号那一问的回包（整份，JSON）：行按末段名作键（没有名字的那一行按位置），`info` 是头里业务那一格。
fn whole_json(entries: serde_json::Value, info: serde_json::Value) -> serde_json::Value {
    let rows = entries.as_array().cloned().unwrap_or_default();
    let keys: Vec<String> = rows
        .iter()
        .enumerate()
        .map(|(i, e)| {
            e["name"]
                .as_str()
                .map_or_else(|| format!("#{i}"), str::to_string)
        })
        .collect();
    let up: serde_json::Map<String, serde_json::Value> = keys.iter().cloned().zip(rows).collect();
    serde_json::json!({
        "held": "h1", "whole": true, "same": false,
        "order": keys, "up": up,
        "head": { "total": keys.len(), "info": info },
    })
}

/// 在合成后端那台机器的盘上（`find::testing::synth_fs`）造一棵**结构**上像样的树：名字全合成，不锚在任何活体上。
///
/// 回（根, 这棵树该列出来的那一层）：后者由造法直接写出来，不是列一趟数出来的（两侧不同源）。
fn synth_tree() -> (String, std::collections::BTreeSet<(String, u64, bool)>) {
    use crate::find::testing::synth_fs;
    let root = format!("/srv/ccm-filewin-source-{}", std::process::id());
    synth_fs::remove_all(&root);
    synth_fs::mkdir_all(format!("{root}/Beta"));
    synth_fs::mkdir_all(format!("{root}/alpha"));
    // 下一级里也有一份：列一层不许把它带出来。
    synth_fs::write(format!("{root}/Beta/deeper.txt"), b"x");
    synth_fs::write(format!("{root}/Zeta.txt"), b"0123456789");
    synth_fs::write(format!("{root}/mid.txt"), b"01234");
    let want = [
        ("Beta", 0, true),
        ("alpha", 0, true),
        ("Zeta.txt", 10, false),
        ("mid.txt", 5, false),
    ]
    .into_iter()
    .map(|(n, s, d)| (n.to_string(), s, d))
    .collect();
    (root, want)
}

// 这里原先有一条「`SftpEntry` → 行的映射六格一格不许掉」的判据。
// 窗口进程不再经 SFTP 列目录（没有退路，`D11`）⇒ 那个映射函数连同这条判据一起走了；
// 「后端送的每一格落到行上哪一格」由下面那张逐格表（`files.ls` 的声明现读）接着管。

/// 🔴 **整棵 `filewin/` 上「列一个远端目录」恰好一处，是问后端 `files-ls`；池子那条列目录命令零处。**
///
/// 两处 → 一处：`entry.rs` 那一处（monitor 开窗前替窗口列第一屏）退役，
/// 第一屏由窗口进程自己列（`proc::first_screen` → `source::list_dir`，落在 `source.rs` 那一处上）。下面「恰好两处」那段是历史。
///
/// 上一版这里是两条：「`list_remote` 调的是共用池」＋「池子那条列目录命令
/// 整棵树恰好一处（`source.rs`）」。窗口改成只经通道说 `call` 之后，那条路整条摘了 ⇒ 判据翻面：
///
/// - 问后端 `files-ls` 的地方（它的入参类型 `LsReq` 被用到的地方）恰好两处：
///   `source.rs`（窗口进程里那一次，[`list_via_backend`]）与 `entry.rs`（开窗前那一屏，
///   monitor 进程里经通道宿主的同一个句柄）。**两向相等**，多一处 / 少一处都红。
/// - 池子那条列目录命令在整棵树的生产段里**零处**（零命中守卫，带反向自检）。
/// - 自己开连接 / 借会话的写法**零处**。
///
/// ⚠ 判源码是代理：买的是「只有这两处在问、而且问的是后端」；「后端答得对」由
/// [`listing_has_no_second_road_when_the_backend_refuses`] 那条行为判据买。
#[test]
fn the_whole_filewin_tree_lists_a_remote_directory_only_by_asking_the_backend() {
    // 「整棵 `filewin/`」今天是两棵：本包 ＋ monitor 那一侧 `src/frontend/shell/src/filewin/`（开窗入口 · 起进程）。
    let root = guard_core::addr::filewin_src_root();
    let monitor_side = guard_core::addr::repo_root().join("src/frontend/shell/src/filewin");
    let files: Vec<std::path::PathBuf> = guard_core::files_by_extension(&root, "rs")
        .into_iter()
        .map(|f| root.join(f))
        .chain(
            guard_core::files_by_extension(&monitor_side, "rs")
                .into_iter()
                .map(|f| monitor_side.join(f)),
        )
        .collect();
    assert!(
        files.len() >= 16,
        "`filewin/` 下只扫到 {} 份 `.rs`（{files:?}）—— 扫描面塌了，下面几条在空转",
        files.len()
    );
    let ask_ls = "LsReq";
    let pool_ls = format!("transfer_relay::sftp_{}(", "list_dir");
    let mut asking: Vec<(String, bool)> = Vec::new();
    let mut total_prod = 0usize;
    for path in &files {
        let f = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_default();
        let src = std::fs::read_to_string(path).expect("read filewin rs");
        let prod = guard_core::production_code(&src);
        total_prod += prod.len();
        // 定义那一行（带 `const` 的）不算「问」。
        let uses = prod
            .lines()
            .filter(|l| {
                guard_core::contains_word(l, ask_ls) && !guard_core::contains_word(l, "const")
            })
            .count();
        if uses > 0 {
            asking.push((f.clone(), true));
        }
        assert_eq!(
            prod.matches(pool_ls.as_str()).count(),
            0,
            "`filewin/{f}` 的生产段里又出现了池子那条列目录命令 —— `D11`：没有退路"
        );
        for banned in ["connect_sftp", "russh_sftp", "SftpSession", "with_sftp("] {
            assert!(
                !prod.contains(banned),
                "`filewin/{f}` 的生产段里出现了 `{banned}` —— 这棵树不许自己碰连接／通道"
            );
        }
    }
    assert!(
        total_prod > 20_000,
        "整棵树的生产段只剩 {total_prod} 字节 —— 剥法坏了"
    );
    asking.sort();
    assert_eq!(
        asking,
        // `entry.rs` 那一处（monitor 开窗前替窗口列第一屏）退役：第一屏由窗口进程经 `source::list_dir` 列。
        vec![("source.rs".to_string(), true)],
        "问后端列目录的地方不再是「`source.rs` 一处」"
    );
    // 反向自检：这把尺子认得出池子那条命令（否则上面那条零命中恒真）。
    let fake = format!("fn x() {{ {pool_ls} }}");
    assert_eq!(
        guard_core::production_code(&fake)
            .matches(pool_ls.as_str())
            .count(),
        1
    );
}

/// 上一级目录：**只有一个算法，而它只认 `/`。**
///
/// 🔴 它**不许**借 `std::path` —— 在 Windows 上 `Path` 把 `\` 也当分隔符，
/// 于是远端一个名字里含反斜杠的目录会被切成两级（而 SFTP 的路径分隔符只有 `/`）。
///
#[test]
fn walking_up_uses_slashes_only_and_never_the_platform_separator() {
    // 相等断言，逐个：
    assert_eq!(parent_dir("/a/b/c"), "/a/b");
    assert_eq!(parent_dir("/a/b/c/"), "/a/b");
    assert_eq!(parent_dir("/a"), "/");
    assert_eq!(parent_dir("/"), "/", "到根了还往上走");
    assert_eq!(parent_dir(""), "/");
    // 🔴 承重的那一条：反斜杠是**名字的一部分**，不是分隔符。
    assert_eq!(
        parent_dir("/srv/a\\b/c"),
        "/srv/a\\b",
        "远端路径里的反斜杠被当成分隔符了 —— 那是 `std::path` 在 Windows 上的行为，\
         而这条路上不许用它"
    );
    // 🔴 反斜杠在**最后一段**里：这一格才分得开「只认 `/`」与「`\` 也算」（上面那格两种切法同答：
    //    `Path::parent` 只摘掉末段，`a\b` 在前缀里原样留着）。
    assert_eq!(
        parent_dir("/srv/a\\b"),
        "/srv",
        "末段里的反斜杠被当成分隔符了"
    );
    // 🔴 **阴性对照**：「`\` 也当分隔符」那一形（`std::path` 在 Windows 上就是它）在这一格上答得不同
    //    ⇒ 上面那一比不是恒真的。上一版只在 Windows 上比、且比的是上面那格（两种切法同答）⇒ Windows runner 上红、Linux 上从没跑过。
    let also_backslash = |p: &str| -> String {
        let t = p.trim_end_matches(['/', '\\']);
        match t.rfind(['/', '\\']) {
            Some(0) | None => "/".to_string(),
            Some(i) => t[..i].to_string(),
        }
    };
    assert_ne!(
        also_backslash("/srv/a\\b"),
        parent_dir("/srv/a\\b"),
        "「`\\` 也算分隔符」那一形与本算法答得一样 —— 上面那一比买不到东西"
    );
    // 那一形确是 Windows 上 `std::path` 的行为（不是立给自己打的靶子）。
    #[cfg(windows)]
    assert_eq!(
        std::path::Path::new("/srv/a\\b")
            .parent()
            .map(|p| p.to_string_lossy().to_string()),
        Some(also_backslash("/srv/a\\b")),
        "阴性对照那一形不是这台机器上 `std::path` 的答案"
    );
}

// ════════════════════════════════════════════════════════════════════════
// 🔴远端 home 那一跳 ——问的是后端 `files-home`
// ════════════════════════════════════════════════════════════════════════
//
// 问 home 那一趟要一个起着的后端（〔09-28 裁 3〕窗口进程的 `proc::first_screen`）⇒ 有逻辑的两段抽成了
// `home_from_reply`（解字节）与 `start_dir_from_home`（能不能当起点），判据全落在它们身上。
// 失败路径那一半（问不到就别开窗、带原话）住 `proc_tests::the_first_screen_asks_home_only_when_told_nothing`。
// ⚠ 第七刀那一版问的是 SFTP 的 `realpath(".")`；「服务端」「对面」这些字眼说的都是那台机器。

/// 后端那条应答 → 起点：字符串 · `b16`（合法 UTF-8 的）两形都收；
/// 不是合法 UTF-8 / 缺 `path` / 形状不对 ⇒ **报错**，不有损解码去开一个别处的窗。
#[test]
fn the_home_reply_is_decoded_as_bytes_and_refused_when_it_cannot_address_a_directory() {
    // 解回包类型（`ask_typed` 那一步）再交 `home_from_reply`：两步任一不过都是报错。
    let home_from_reply = |v: &serde_json::Value| {
        reply_of::<cmd_wire::files::HomeReq>(v.clone()).and_then(super::home_from_reply)
    };
    assert_eq!(
        home_from_reply(&serde_json::json!({ "path": "/home/u/" })).unwrap(),
        "/home/u"
    );
    // `/home/u` 的十六进制形 —— 后端对非 UTF-8 才出这一形，但合法的也得收。
    assert_eq!(
        home_from_reply(&serde_json::json!({ "path": { "b16": "2f686f6d652f75" } })).unwrap(),
        "/home/u"
    );
    for (bad, what) in [
        (
            serde_json::json!({ "path": { "b16": "2f686fff" } }),
            "不是合法 UTF-8",
        ),
        (serde_json::json!({}), "缺 `path`"),
        (serde_json::json!({ "path": 7 }), "形状不对"),
        (serde_json::json!({ "path": "relative/home" }), "相对路径"),
    ] {
        let e = home_from_reply(&bad).expect_err(&format!("{what} 竟然被当成了起点"));
        assert!(!e.trim().is_empty(), "{what} 的报错是空串");
    }
}

/// 规矩的服务端回一条绝对路径 ⇒ 原样当起点。
#[test]
fn an_absolute_answer_becomes_the_start_directory() {
    assert_eq!(start_dir_from_home("/home/user").unwrap(), "/home/user");
    // 周围的空白不算内容（SFTP 的实现里见过带尾换行的）。
    assert_eq!(start_dir_from_home("  /srv/data\n").unwrap(), "/srv/data");
    // 根自己是合法起点。
    assert_eq!(start_dir_from_home("/").unwrap(), "/");
}

/// 末尾那个 `/` 剥掉 —— **一个规范形**，而它**不是**承重的。
///
/// # ⚠ 它不是「否则『上一级』会卡住」
///
/// `parent_dir` 的远端那一支**第一句**就是 `cwd.trim_end_matches('/')`
/// ⇒ `/srv/data/` 与 `/srv/data` 都回 `/srv`，「上一级」那颗按钮不会因为尾斜杠原地不动。
/// 别把这条判据「加强」成那个理由：下面那半把它钉成了读数。
///
/// ⇒ 那这一步还剥不剥？**剥** —— 但买到的只有「路径在窗口里只有一种写法」
/// （工具栏那行 `{label} : {cwd}` 与 `navigate_to` 的相等判定看同一个串），
/// **不是**「否则某个功能会坏」。本条断的就是这一件，不多说。
#[test]
fn a_trailing_slash_is_normalised_away_into_one_canonical_form() {
    assert_eq!(start_dir_from_home("/srv/data/").unwrap(), "/srv/data");
    // 根那一格**不能**被剥成空串。
    assert_eq!(start_dir_from_home("///").unwrap(), "/");
    // 两种写法归一（这就是「一种写法」那句话的相等断言）。
    assert_eq!(
        start_dir_from_home("/srv/data/").unwrap(),
        start_dir_from_home("/srv/data").unwrap()
    );

    // 🔴 把那个假前提**钉成读数**：`parent_dir` 自己就吃得下尾斜杠
    //    ⇒ 哪天它不吃了，本条会红，而那时才轮到「剥这一步变承重了」这句话。
    assert_eq!(
        parent_dir("/srv/data/"),
        parent_dir("/srv/data"),
        "`parent_dir` 不再自己吃尾斜杠了 —— 那么 `start_dir_from_home` 里剥那一步\
         就从「规范形」升级成「承重」，回头把上面那段头注重写"
    );
}

/// 🔴 对面答得不像话 ⇒ **报错，不拿它去开窗**。
///
/// 少了这一条，一个空串或相对路径会被原样当成起点 ⇒ 窗口出来了、里面是空的，
/// 而那正是 `entry.rs` 头注花一整节要避免的那一形。
#[test]
fn an_answer_we_cannot_use_as_a_start_is_an_error_not_a_blank_window() {
    for bad in ["", "   ", "\n", "home/user", "./x", "C:\\Users\\user"] {
        let e = start_dir_from_home(bad).expect_err(&format!("`{bad:?}` 竟然被当成了合法起点"));
        assert!(!e.trim().is_empty(), "`{bad:?}` 的报错是空串");
        // 报错里要带上对面那句原文（否则用户不知道是谁答错了）。
        if !bad.trim().is_empty() {
            assert!(e.contains(bad.trim()), "报错没带上对面答的那句原文：{e}");
        }
    }
}

/// 🔴远端 basename —— **只按 `/` 切**。
///
/// 盘上此前已有**三处** `rsplit('/')` 各写一份，这一条钉的是第四处不要再长出来
/// （逐条理由住 `remote_basename` 头注）。
#[test]
fn a_remote_basename_only_ever_splits_on_slashes() {
    assert_eq!(remote_basename("/a/b/c.txt"), "c.txt");
    assert_eq!(remote_basename("/a/b/"), "b", "尾斜杠该被先剥掉");
    assert_eq!(remote_basename("top.txt"), "top.txt", "没有分隔符就是整条");
    assert_eq!(remote_basename("/"), "", "根切不出名字");
    assert_eq!(remote_basename(""), "");
    // 🔴 **反斜杠不是分隔符** —— SFTP 协议恒用 `/`，对面是 Windows 也一样。
    //    拿 `std::path` 切的话，这一条在 Windows 上会回 `b.txt`。
    assert_eq!(
        remote_basename("/srv/a\\b.txt"),
        "a\\b.txt",
        "反斜杠被当成分隔符了 —— 那会把一个名字里含 `\\` 的文件切成两级"
    );
}

// ════════════════════════════════════════════════════════════════════════
// 🔴后端做，前端拿结果 —— 只读那一侧
// ════════════════════════════════════════════════════════════════════════

/// 一条正常的 `files-ls` entry → 一行。
#[test]
fn a_backend_entry_becomes_a_row() {
    let v = serde_json::json!({
        "path": "/srv/data/报表.csv", "shown": "/srv/data/报表.csv", "name": "报表.csv",
        "kind": "file",
        "size": 4096u64,
        "mtime_secs": 1_700_000_000u64, "size_text": "4 KB",
        "class": "text", "type_text": "文本 · CSV",
        "gates": { "preview": { "text": { "cap": 65536 } }, "edit": { "cap": 8388608 } },
    });
    let r = entry(&v).expect("这条 entry 应当解得出来");
    assert_eq!(
        r.size_text.as_deref(),
        Some("4 KB"),
        "大小那一格照后端写好的字"
    );
    // 种类 · 那一列的字 · 门原样带上来（窗口不判）。
    assert_eq!(r.class, cmd_wire::files::FileClass::Text);
    assert_eq!(r.type_text, "文本 · CSV");
    assert_eq!(
        r.gates.as_ref().map(|g| g.edit.clone()),
        Some(cmd_wire::files::Gate::Cap(8388608))
    );
    assert_eq!(r.path, "/srv/data/报表.csv");
    assert_eq!(r.name, "报表.csv", "名字是那台切好的末段");
    assert!(!r.is_dir);
    assert_eq!(r.size, 4096);
    assert!(!r.lossy_name);
}

/// `kind` 是**四值**，而窗口今天只认 `dir` 一档。
///
/// ⚠ 后端分得出符号链接而窗口分不出 —— 那一格**没接**，这里把它钉成读数：
/// 哪天窗口要在行上画链接标记，改的是这一条。
#[test]
fn only_dir_counts_as_a_directory_and_the_rest_are_flattened() {
    for (kind, want_dir) in [
        ("dir", true),
        ("file", false),
        ("symlink", false),
        ("other", false),
    ] {
        let v = serde_json::json!({ "path": format!("/a/{kind}"), "shown": format!("/a/{kind}"), "name": kind, "kind": kind, "class": "other", "type_text": "" });
        let r = entry(&v).unwrap();
        assert_eq!(r.is_dir, want_dir, "`kind={kind}` 判错了");
    }
    // `size` 缺了不整条失败（读不到 stat 也照样给一行）。
    let v = serde_json::json!({ "path": "/a/x", "shown": "/a/x", "name": "x", "kind": "file", "class": "other", "type_text": "" });
    assert_eq!(entry(&v).unwrap().size, 0);
}

/// 🔴 **`lossy_name` 这一格当场变准了 —— 而旧那份是一个猜。**
///
/// `name.contains('\u{FFFD}')` 那种写法：
/// 它把「转换时产生了替换字符」与「这个文件真叫这个名字」混成一件事
/// ⇒ 一个**真叫** `\u{FFFD}` 的文件会被误判成有损，于是复制/改名/删除三颗按钮
/// 对它一颗都不画（复制那道门与 `is_writable` 都看这一格）。
///
/// 新写法看的是**字节**：`files-ls` 的 `path` 走原始字节
/// （字符串 或 `{"b16":…}`）⇒ 有损与否是**事实**不是猜。
#[test]
fn lossiness_is_a_fact_about_the_bytes_not_a_guess_about_the_string() {
    // ① 真叫 U+FFFD 的文件：**合法 UTF-8**，不该判成有损。
    let v = serde_json::json!({ "path": "/a/\u{FFFD}怪名", "shown": "/a/\u{FFFD}怪名", "name": "\u{FFFD}怪名", "kind": "file", "class": "other", "type_text": "" });
    let r = entry(&v).unwrap();
    assert!(
        !r.lossy_name,
        "一个**真叫**替换字符的文件被判成了有损 —— 那正是旧那份 `contains('\\u{{FFFD}}')` 的错法。\n\
         后果具体：复制 / 改名 / 删除三颗按钮对它一颗都不画"
    );
    // 阴性对照：旧那份写法在同一条输入上**确实**会判错（证明上面那一比不是空真）。
    assert!(
        r.name.contains('\u{FFFD}'),
        "夹具没造出那个字符 —— 本条此刻在量别的东西"
    );

    // ② 真的非 UTF-8 字节（走 `{"b16":…}`）⇒ 判成有损。
    //    `/a/` ＋ 一个孤立的 0xFF（任何 UTF-8 序列里都不合法）。
    let hex = "2f612fff";
    let v2 = serde_json::json!({ "path": { "b16": hex }, "shown": { "b16": hex }, "name": { "b16": "ff" }, "kind": "file", "class": "other", "type_text": "" });
    let r2 = entry(&v2).unwrap();
    assert!(r2.lossy_name, "非 UTF-8 字节没被判成有损");
    assert!(
        r2.name.contains('\u{FFFD}'),
        "画出来那一份该是有损的：{}",
        r2.name
    );
}

/// 形状不对的 entry ⇒ **报错，不悄悄跳过那一行**。
///
/// 悄悄跳过的后果：目录里少一个文件，而屏幕上没有任何提示 ——
/// 与「这个文件不存在」分不开。
#[test]
fn an_entry_we_cannot_read_is_an_error_not_a_skipped_row() {
    for bad in [
        serde_json::json!({ "kind": "file" }),
        serde_json::json!({ "path": 42, "kind": "file", "class": "other", "type_text": "" }),
        serde_json::json!({ "path": { "b16": "zz" }, "kind": "file" }),
    ] {
        let e = entry(&bad).expect_err(&format!("`{bad}` 竟然解出来了"));
        assert!(!e.trim().is_empty(), "报错是空串");
    }
    // 阴性对照：正常那条解得出来（否则上面可以靠「什么都报错」全绿）。
    assert!(entry(&serde_json::json!({ "path": "/a", "shown": "/a", "name": "a", "kind": "dir", "class": "other", "type_text": "" })).is_ok());
}

/// 一屏照后端排好的先后摆：窗口不重排（喂一份「不像排过」的序，出来一模一样）。
#[test]
fn a_screenful_keeps_the_backends_order() {
    let d = whole_json(
        serde_json::json!([
            { "path": "/a/zebra.txt", "shown": "/a/zebra.txt", "name": "zebra.txt", "kind": "file", "class": "other", "type_text": "" },
            { "path": "/a/Apple", "shown": "/a/Apple", "name": "Apple",     "kind": "dir", "class": "other", "type_text": "" },
            { "path": "/a/beta.txt", "shown": "/a/beta.txt", "name": "beta.txt",  "kind": "file", "class": "other", "type_text": "" },
        ]),
        serde_json::json!({ "shown": "/a", "up": null, "truncated": false, "crumbs": [], "total": 3, "unreadable": 0 }),
    );
    let (rows, cut) = rows_from_ls_data(&d).expect("这一份该解得出来");
    let names: Vec<&str> = rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["zebra.txt", "Apple", "beta.txt"]);
    assert!(!cut.truncated);
}

/// 🔴 **解不出的一行 ⇒ 整趟报错，不悄悄跳过。**
///
/// # 这一条是死值验逼出来的
///
/// 第一版只抽了 `row_from_ls_entry`，而 `list_via_backend` 里那个 `?` 没人钉
/// ⇒ 死值验把它换成 `if let Ok(r) = … { out.push(r) }`（悄悄跳过）时
/// **一条判据都不红**。而悄悄跳过的后果是：目录里少一个文件、屏幕上没有提示，
/// 与「这个文件不存在」分不开。
#[test]
fn one_unreadable_entry_fails_the_whole_screen_instead_of_vanishing() {
    let info = serde_json::json!({ "shown": "/a", "up": null, "truncated": false, "crumbs": [], "total": 3, "unreadable": 0 });
    let d = whole_json(
        serde_json::json!([
            { "path": "/a/good.txt", "shown": "/a/good.txt", "name": "good.txt", "kind": "file", "class": "other", "type_text": "" },
            { "kind": "file" },                       // 没有 path
            { "path": "/a/also-good", "shown": "/a/also-good", "name": "also-good", "kind": "dir", "class": "other", "type_text": "" },
        ]),
        info.clone(),
    );
    let e = rows_from_ls_data(&d).expect_err("有一条解不出来，整趟却成功了 —— 那一行被悄悄吞了");
    assert!(
        copy_core::copy_matches("reason.content.unparsable", &e),
        "报错不是「回包认不出」那一句：{e}"
    );
    // 阴性对照：三条都好的时候它成得了（否则上面可以靠「什么都失败」全绿）。
    let ok = whole_json(
        serde_json::json!([ { "path": "/a/x", "shown": "/a/x", "name": "x", "kind": "file", "class": "other", "type_text": "" } ]),
        info,
    );
    assert_eq!(rows_from_ls_data(&ok).unwrap().0.len(), 1);
}

/// `truncated` 带得回来；缺了这一格 ⇒ 回包认不出（不再悄悄当没截断：形状由两端共用的类型定）。
#[test]
fn truncation_is_carried_back_not_dropped() {
    let d = whole_json(
        serde_json::json!([]),
        serde_json::json!({ "shown": "/a", "up": null, "crumbs": [], "truncated": true, "total": 9, "unreadable": 0 }),
    );
    assert!(
        rows_from_ls_data(&d).unwrap().1.truncated,
        "截断那一格被丢了"
    );
    let d2 = whole_json(
        serde_json::json!([]),
        serde_json::json!({ "shown": "/a", "up": null, "crumbs": [] }),
    );
    assert!(rows_from_ls_data(&d2).is_err(), "缺了截断那一格却解出来了");
}

/// 🔴**后端说不行 ⇒ 列目录就是失败，没有第二条路**（`D11`）。
///
/// 上一版这里是反面：「退路在、排在问后端之后、只有一支」（源码代理，钉三行的行序）。
/// 退路拿掉之后它换成**行为**判据 —— 挂一台合成后端（真回环、真钥匙、真 `dial`）：
/// ① 后端答得出 ⇒ 一屏回来，而且**是后端那一份**（名字与大小逐格相等）；
/// ② 后端拒（目录读不进去）⇒ `Err`，那句话里带着后端的码 —— 不是一屏空的、不是「退回去自己列」。
/// ③ 线上恰好一条 `files-ls`（没有第二趟、也没有别的命令被悄悄发出去）。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn listing_has_no_second_road_when_the_backend_refuses() {
    use crate::find::testing::{synth_fs, wire_up, Declared, FakeBackend};
    const CMD_LS: &str = <cmd_wire::files::LsReq as cmd_wire::Call>::NAME;
    let (dir, want) = synth_tree();
    let wired = wire_up(
        "source-ls",
        FakeBackend::new(&[CMD_LS], Declared::default()),
    )
    .await;
    let cfg = wired.origin.clone();
    let src = Source::remote(cfg);
    // ① 后端答得出。
    let (rows, cut) = screen_of(
        &list_dir(&wired.line, &src, &dir, Sort::default())
            .await
            .expect("后端答得出，窗口这一侧却失败了"),
    );
    let got: std::collections::BTreeSet<_> = rows
        .iter()
        .map(|r| (r.name.clone(), r.size, r.is_dir))
        .collect();
    assert_eq!(got, want, "经通道回来的那一屏与那台盘上造的那一层不等");
    assert!(!rows.is_empty(), "合成树是空的 —— 上面那条相等在空集上成立");
    assert_eq!(
        cut,
        crate::source::Cut {
            total: want.len() as u64,
            // 合成后端不报上一级（`up: null`）⇒ 照它说到顶了。
            at_root: true,
            // 头到了 ⇒ 箭头照那台答的那一列（缺省排法 ⇒ 名称、A 在前）。
            caret: Some(crate::source::Caret {
                by: crate::source::SortBy::Name,
                descending: false,
            }),
            ..Default::default()
        }
    );
    // ② 后端拒 ⇒ 失败，带那台的原话（码不上屏）。
    let e = list_dir(&wired.line, &src, "/definitely/not/here", Sort::default())
        .await
        .expect_err("后端拒了，窗口却交出了一屏");
    assert!(
        copy_core::copy_matches("beFilesRead.ls.unreadable", &e) && !e.contains("not_found"),
        "那句话里没有后端的原话，或错误码上了屏：{e}"
    );
    // ③ 线上恰好两条 `files-ls`（① 一条、② 一条），没有别的。
    assert_eq!(wired.cmds(), [CMD_LS, CMD_LS]);
    synth_fs::remove_all(&dir);
}

/// 要求：「只有远端，没有本机」（远端路径恒用 `/`）—— Windows runner 上那一形**在这台 Linux 上也跑一遍**。
///
/// 合成后端拿本机临时目录演远端，Windows 上那条目录是 `C:\…`。注入 `\` 当本机分隔符：
/// ① 原样交给窗口（上一版夹具就这样）⇒ 面包屑里冒出整条根 —— 正是
///    `listing_has_no_second_road_when_the_backend_refuses` 与 `find` 那两条在 Windows 上的红；
/// ② 过夹具的 `remote_form_with` ⇒ 面包屑逐级、上一级回到根（一行的名字由那台切好交来，窗口不切）。
#[test]
fn a_windows_temp_dir_is_split_by_the_window_only_after_the_fixture_makes_it_posix() {
    use crate::find::testing::remote_form_with;
    let root = r"C:\Users\RUNNER~1\AppData\Local\Temp\ccm-filewin-1";
    let child = format!(r"{root}\alpha");
    let crumbs_like_root = |r: &str| {
        breadcrumbs(r)
            .into_iter()
            .filter(|(t, _)| t.starts_with(r))
            .count()
    };
    // ① 不换：切不开。
    assert_eq!(crumbs_like_root(root), 1);
    // ② 换成远端那一形：切得开。
    let (r, c) = (remote_form_with(root, '\\'), remote_form_with(&child, '\\'));
    assert_eq!(r, "C:/Users/RUNNER~1/AppData/Local/Temp/ccm-filewin-1");
    assert_eq!(parent_dir(&c), r);
    assert_eq!(crumbs_like_root(&r), 0);
}

// ════════════════════════════════════════════════════════════════════════
// 🔴〔补齐五项 2026-09-23〕排序 · 面包屑 · 修改时间 · 逐格表
// ════════════════════════════════════════════════════════════════════════

/// 表头那四列是**闭集**，缺省按名称；时间与大小第一下从大到小，再点一下反过来，换一列从那一列的第一下起。
#[test]
fn the_four_columns_and_how_a_click_turns_the_order() {
    assert_eq!(SortBy::default(), SortBy::Name);
    let labels: Vec<String> = crate::rows::ORDER
        .iter()
        .map(|b| crate::rows::column_label(*b))
        .collect();
    assert_eq!(
        labels,
        [
            copy_core::copy_static!("machineForm.field.name"),
            copy_core::copy_static!("rsFilewinSource.sort.mtime"),
            copy_core::copy_static!("rsFilewinSource.sort.type"),
            copy_core::copy_static!("rsFilewinSource.sort.size")
        ]
    );
    // 那一列是不是从大到小由那台判（回包头的 `descending`，后端判据钉），窗口只交 `by` 与 `reverse`。
    let s = Sort::default();
    let t = after_click(s, SortBy::Mtime);
    assert_eq!((t.by, t.reverse), (SortBy::Mtime, false));
    let t2 = after_click(t, SortBy::Mtime);
    assert_eq!((t2.by, t2.reverse), (SortBy::Mtime, true));
    assert_eq!(after_click(t2, SortBy::Name), Sort::default());
}

/// 面包屑：根在最前，每一段各是一个可点的前缀；`//` 与尾巴上的 `/` 不生出空段。
#[test]
fn breadcrumbs_are_every_prefix_with_the_root_first() {
    let own = |v: &[(&str, &str)]| -> Vec<(String, String)> {
        v.iter()
            .map(|(a, b)| ((*a).to_string(), (*b).to_string()))
            .collect()
    };
    assert_eq!(
        breadcrumbs("/home/u/带空格 的目录/"),
        own(&[
            ("/", "/"),
            ("home", "/home"),
            ("u", "/home/u"),
            ("带空格 的目录", "/home/u/带空格 的目录"),
        ])
    );
    assert_eq!(
        breadcrumbs("/a//b"),
        own(&[("/", "/"), ("a", "/a"), ("b", "/a/b")])
    );
    // 到顶与空串：恰好一格（根自己），不是零格。
    assert_eq!(breadcrumbs("/"), own(&[("/", "/")]));
    assert_eq!(breadcrumbs(""), own(&[("/", "/")]));
    // 🔴 与 `parent_dir` 同一种切法：每一格的「去哪儿」再取一次上一级，正好是前一格。
    let crumbs = breadcrumbs("/srv/a/b/c");
    for w in crumbs.windows(2) {
        assert_eq!(
            parent_dir(&w[1].1),
            w[0].1,
            "面包屑与「上一级」两种切法漂开了"
        );
    }
    // ⚠ 反斜杠**不是**分隔符（远端路径恒用 `/`）。
    assert_eq!(breadcrumbs("/a\\b").len(), 2);
}

/// 修改时间按本机时区画：当天只写时分、今年写月日、往年写年月日；完整时间到秒；时区差跨日也对（期望手写）。
#[test]
fn a_modification_time_is_printed_in_local_time_short_this_year() {
    // 2023-11-14T22:13:20Z（`date -u -d @1700000000` 现打）。
    let t = mtime_text_at(1_700_000_000, 0, (2026, 10, 5));
    assert_eq!(
        (t.short.as_str(), t.full.as_str()),
        ("2023-11-14", "2023-11-14 22:13:20")
    );
    // 东八区：跨过午夜进了第二天；同一年 ⇒ 月日；就是今天 ⇒ 时分。
    let t = mtime_text_at(1_700_000_000, 8 * 3600, (2023, 1, 1));
    assert_eq!(
        (t.short.as_str(), t.full.as_str()),
        ("11-15", "2023-11-15 06:13:20")
    );
    assert_eq!(
        mtime_text_at(1_700_000_000, 8 * 3600, (2023, 11, 15)).short,
        "06:13"
    );
    assert_eq!(
        mtime_text_at(1_700_000_000, 0, (2023, 11, 15)).short,
        "11-14"
    );
    // 西五区：纪元零点往回退进 1969 年。
    assert_eq!(
        mtime_text_at(0, -5 * 3600, (2026, 1, 1)).short,
        "1969-12-31"
    );
    // 闰日。
    assert_eq!(mtime_text_at(951_782_400, 0, (2000, 3, 1)).short, "02-29");
}

/// `files-ls` 回包里的字段名 —— 从两端共用的那份线上类型（`cmd_wire::files::LsReply` ＝ `Patch<LsHead, LsEntry>`）现取：
/// 每一格都填上的一份序列化出来，顶层 · 头 · 头里业务那一格 · 那一行的键并在一起。
fn backend_ls_fields() -> std::collections::BTreeSet<String> {
    use cmd_wire::files::{FileKind, LinkTo, LsEntry, LsHead, LsReply, WirePath};
    let row = LsEntry {
        path: WirePath::from("/a"),
        shown: WirePath::from("/a"),
        name: WirePath::from("a"),
        kind: FileKind::Symlink,
        size: Some(1),
        size_text: Some(String::new()),
        mtime_secs: Some(1),
        mtime_text: Some(String::new()),
        mtime_full: Some(String::new()),
        link_dir: Some(true),
        link_to: Some(LinkTo::Dir),
        class: cmd_wire::files::FileClass::Folder,
        type_text: String::new(),
        gates: Some(cmd_wire::files::Gates {
            preview: cmd_wire::files::PreviewGate::No(String::new()),
            view: None,
            edit: cmd_wire::files::Gate::Cap(1),
        }),
        hidden: true,
    };
    let full: LsReply = cmd_wire::sync::Patch {
        held: cmd_wire::sync::Held("h".to_string()),
        whole: true,
        same: false,
        order: Some(vec!["a".to_string()]),
        up: [("a".to_string(), row)].into_iter().collect(),
        head: Some(cmd_wire::sync::Head {
            total: 1,
            info: LsHead {
                shown: WirePath::from("/"),
                up: Some(WirePath::from("/")),
                crumbs: Vec::new(),
                truncated: false,
                total: 1,
                unreadable: 0,
                at_home: false,
                by: cmd_wire::files::LsSortBy::Name,
                descending: false,
                next: Some("a".to_string()),
                exact: Some(true),
            },
        }),
        seen: Some(cmd_wire::cells::SeenAt {
            at_ms: 1,
            said: cmd_wire::cells::Words(String::new()),
        }),
    };
    let v = serde_json::to_value(&full).unwrap();
    let mut out: std::collections::BTreeSet<String> =
        v.as_object().unwrap().keys().cloned().collect();
    out.extend(v["head"].as_object().unwrap().keys().cloned());
    out.extend(v["head"]["info"].as_object().unwrap().keys().cloned());
    out.extend(v["up"]["a"].as_object().unwrap().keys().cloned());
    out
}

/// 一条 entry 的 JSON ⇒ 窗口那一行（先按线上类型解：形状不对 ⇒ 解不出）。
fn entry(v: &serde_json::Value) -> Result<Listed, String> {
    serde_json::from_value::<cmd_wire::files::LsEntry>(v.clone())
        .map(|e| row_from_ls_entry(&e))
        .map_err(|e| e.to_string())
}

/// 🔴 **后端送的每一格 ↔ 窗口这一行的哪一格** —— `row_from_ls_entry` 头注那张表的可判形态。
///
/// 左栏的人群**现取两端共用的回包类型**（[`backend_ls_fields`]），与下面这张表**两向相等**
/// ⇒ 后端多送一格而窗口没说它去哪 / 表里写着一格而后端早不送了，两种都红。
/// 右栏每一格各挂一条**行为**断言（不判源码）。
#[test]
fn the_field_by_field_table_between_backend_and_window_is_a_judge() {
    const TABLE: &[(&str, &str)] = &[
        ("held", "Shown::held（原样存着，下一趟交回）"),
        ("whole", "Shown::apply（换成整份）"),
        ("same", "Shown::apply（只换记号）"),
        ("order", "那一屏有几行 · 先后（screen_of 照它摊开）"),
        ("head", "Shown::head（截断那几格从它来）"),
        (
            "seen",
            "Listing::seen（断线条「离线 · 采样于 …」那一句，原样；缺 ＝ 只说离线）",
        ),
        ("info", "LsHead（截断 · 一共几项 · 读不出几项）"),
        ("kind", "is_dir ＋ link"),
        ("link_dir", "link_dir（缺 ＝ 否）"),
        ("link_to", "link_broken（`missing` ⇒ 断了；缺 ＝ 否）"),
        ("total", "Cut::total"),
        ("mtime_secs", "mtime_secs（缺 ＝ None）"),
        (
            "mtime_text",
            "mtime_text（后端写好的短写法，原样；缺 ＝ None）",
        ),
        (
            "mtime_full",
            "mtime_full（后端写好的完整写法，原样；缺 ＝ None）",
        ),
        ("path", "path"),
        (
            "name",
            "name · lossy_name · raw_name（那台按自己的分隔符切好的末段）",
        ),
        (
            "up",
            "变了的那几行（Shown::apply 换进去）；头里那一格（上一级）窗口不读，照当前目录切",
        ),
        ("crumbs", "窗口不读（面包屑照当前目录切）"),
        (
            "shown",
            "窗口不读（头与每一行的显示形给手机选目录那一屏；窗口画面包屑与名字）",
        ),
        ("size", "size（缺 ＝ 0）"),
        ("size_text", "size_text（大小那一格，原样）"),
        ("class", "class（画哪种图标，原样）"),
        ("type_text", "type_text（「类型」那一列，原样）"),
        ("gates", "gates（预览 · 看图 · 编辑那几道门，原样）"),
        (
            "hidden",
            "hidden（淡一级 · 切成不显示时收起，原样；缺 ＝ 否）",
        ),
        ("truncated", "界面上那句「只拿到了前 N 条」"),
        ("unreadable", "界面上那句「有 n 项读不出来」"),
        ("at_home", "左栏「家」那一项亮不亮"),
        ("by", "表头箭头画在哪一列（Cut::caret）"),
        ("descending", "表头那一列的箭头朝哪（Cut::caret）"),
        (
            "next",
            "窗口不读（续页游标给命令行逐页取；窗口按 `range` 取可见那一窗）",
        ),
        ("exact", "窗口不读（跟 `next` 同进同出）"),
    ];
    let declared: std::collections::BTreeSet<String> =
        TABLE.iter().map(|(k, _)| (*k).to_string()).collect();
    assert_eq!(
        backend_ls_fields(),
        declared,
        "`files-ls` 回包类型里的字段与窗口这张逐格表对不上"
    );

    // ── 右栏：逐格行为 ──
    let one = |v: serde_json::Value| entry(&v).expect("这一条该解得出来");
    // kind：两格，不是一格。
    let link = one(
        serde_json::json!({ "path": "/a/l", "shown": "/a/l", "name": "l", "kind": "symlink", "class": "other", "type_text": "" }),
    );
    assert!(link.link && !link.is_dir, "symlink 没落成 link");
    let dir = one(
        serde_json::json!({ "path": "/a/d", "shown": "/a/d", "name": "d", "kind": "dir", "class": "other", "type_text": "" }),
    );
    assert!(dir.is_dir && !dir.link);
    let file = one(
        serde_json::json!({ "path": "/a/f", "shown": "/a/f", "name": "f", "kind": "file", "class": "other", "type_text": "" }),
    );
    assert!(!file.is_dir && !file.link);
    // link_dir：链接且为真 ⇒ 点得进去（is_dir 仍为假：删 / 复制按链接本身算）；缺 ⇒ 否。
    let to_dir = one(
        serde_json::json!({ "path": "/a/ld", "shown": "/a/ld", "name": "ld", "kind": "symlink", "link_dir": true, "class": "folder", "type_text": "" }),
    );
    assert!(to_dir.link && to_dir.link_dir && !to_dir.is_dir && to_dir.opens_as_dir());
    assert!(!link.link_dir && !link.opens_as_dir());
    // link_to：`missing` ⇒ 断了的链接；指向得到的 ⇒ 不是。
    let broken = one(
        serde_json::json!({ "path": "/a/bl", "shown": "/a/bl", "name": "bl", "kind": "symlink", "link_to": "missing", "class": "other", "type_text": "" }),
    );
    assert!(broken.link_broken && !to_dir.link_broken && !link.link_broken);
    // mtime_secs：原样；缺了是 None，不是 0（1970）。
    let t = one(
        serde_json::json!({ "path": "/a/t", "shown": "/a/t", "name": "t", "kind": "file", "mtime_secs": 1_700_000_000u64, "class": "other", "type_text": "" }),
    );
    assert_eq!(t.mtime_secs, Some(1_700_000_000));
    assert_eq!(file.mtime_secs, None);
    // mtime_text · mtime_full：后端按那台本地钟写好的两格，原样（窗口不换算）；缺了是 None。
    let tx = one(
        serde_json::json!({ "path": "/a/x", "shown": "/a/x", "name": "x", "kind": "file", "mtime_secs": 1u64, "mtime_text": "10-02", "mtime_full": "2026-10-02 15:01:23", "class": "other", "type_text": "" }),
    );
    assert_eq!(
        (tx.mtime_text.as_deref(), tx.mtime_full.as_deref()),
        (Some("10-02"), Some("2026-10-02 15:01:23"))
    );
    assert_eq!(
        (file.mtime_text.as_deref(), file.mtime_full.as_deref()),
        (None, None)
    );
    // size：缺 ⇒ 0。
    let s = one(
        serde_json::json!({ "path": "/a/s", "shown": "/a/s", "name": "s", "kind": "file", "size": 42, "class": "other", "type_text": "" }),
    );
    assert_eq!((s.size, file.size), (42, 0));
    // hidden：原样（窗口不按名字判）；缺 ⇒ 否。
    let veiled = one(
        serde_json::json!({ "path": "/a/v", "shown": "/a/v", "name": "v", "kind": "file", "hidden": true, "class": "other", "type_text": "" }),
    );
    let dotted = one(
        serde_json::json!({ "path": "/a/.d", "shown": "/a/.d", "name": ".d", "kind": "file", "class": "other", "type_text": "" }),
    );
    assert_eq!((veiled.hidden, dotted.hidden), (true, false));
    // name：那台切好的末段；有损那一格跟着**名字那一段**的字节走（目录有损、名字干净 ⇒ 名字照样能用）。
    let lossy = one(
        serde_json::json!({ "path": { "b16": "2f612f66ff" }, "shown": { "b16": "2f612f66ff" }, "name": { "b16": "66ff" }, "kind": "file", "class": "other", "type_text": "" }),
    );
    assert!(lossy.lossy_name && lossy.name.ends_with('\u{FFFD}'));
    let in_lossy_dir = one(
        serde_json::json!({ "path": { "b16": "2fff2f72656164" }, "shown": { "b16": "2fff2f72656164" }, "name": "read", "kind": "file", "class": "other", "type_text": "" }),
    );
    assert_eq!(
        (
            in_lossy_dir.name.as_str(),
            in_lossy_dir.lossy_name,
            &in_lossy_dir.raw_name
        ),
        ("read", false, &None),
        "目录不是合法 UTF-8、名字是 —— 这一行被当成了名字有损"
    );
    assert_eq!(file.name, "f");
    // order · up · head：换进手上那一份、照先后摊开（截断那几格从头来）。
    let (rows, cut) = rows_from_ls_data(&whole_json(
        serde_json::json!([ { "path": "/a/x", "shown": "/a/x", "name": "x", "kind": "file", "class": "other", "type_text": "" } ]),
        serde_json::json!({ "shown": "/a", "up": null, "crumbs": [], "truncated": true, "unreadable": 3, "total": 9, "at_home": false, "by": "size", "descending": true }),
    ))
    .unwrap();
    assert_eq!(
        (rows.len(), cut),
        (
            1,
            crate::source::Cut {
                truncated: true,
                unreadable: 3,
                total: 9,
                at_home: false,
                at_root: true,
                // 箭头那一列与朝向照回包头那两格（窗口不自己算）。
                caret: Some(crate::source::Caret {
                    by: crate::source::SortBy::Size,
                    descending: true,
                }),
            }
        )
    );
}

/// 🔴 **盘上每一处按 `/` 切远端路径的地方都在这张表里，表里也没有死行。**
///
/// `WirePath::{parent, tail, child}` 与 `breadcrumbs` 的头注说「多一份切法就多一种
/// 『Windows 上 `\` 被当分隔符』的机会」—— 这一条把那句话从散文变成相等断言。
///
/// # 人群与口径
///
/// - 人群：`filewin/` 生产段（`guard_core::production_code` 剥过测试与注释）。那是五棵：
///   窗口包本身 · monitor 那一侧 `shell/src/filewin/`（开窗入口也切「跳到这个文件」）· 契约 crate `filewin-contract` ·
///   `batch-core`（复制一组的公共根）· `cmd-wire`（`WirePath` 上那一份切法，窗口与开窗入口都调它）；后四棵的键带前缀。
/// - 算一处「切」：一行里出现 `.split('/')` · `.rsplit('/')` · `.rfind('/')` ·
///   `.split_terminator('/')` 任一形；记成 `(文件, 所在函数)`。
/// - ⚠ **不算**：`trim_end_matches('/')`（剥尾巴，不切）· `push('/')`（拼，下一条管）·
///   `matches('/').count()`（数深度，不切）。它们不产生「哪一段是名字」的判断。
#[test]
fn every_place_that_splits_a_remote_path_is_declared() {
    /// `(文件, 函数, 为什么它可以切)`。
    const DECLARED: &[(&str, &str, &str)] = &[("source.rs", "breadcrumbs", "面包屑那一摞前缀")];
    sites_match(
        &[
            ".split('/')",
            ".rsplit('/')",
            ".rfind('/')",
            ".split_terminator('/')",
        ],
        DECLARED,
        "按 `/` 切远端路径的地方",
    );
}

/// 🔴 **窗口里拼路径（目录 ＋ `/` ＋ 名字）只在 `WirePath::child` 一处**；名字合不合法交那台判（写面带 `single`），这里不判。
/// 算一处「拼」：一行里出现 `.push(b'/')` · `.push('/')` · 格式串里的 `}/{` 任一形。人群与口径同上一条。
#[test]
fn every_place_that_joins_a_remote_path_is_declared() {
    const DECLARED: &[(&str, &str, &str)] = &[
        ("cmd-wire/mod.rs", "child", "拼路径的那一处"),
        ("source.rs", "breadcrumbs", "面包屑那一摞前缀"),
        (
            "cmd-wire/mod.rs",
            "common_dir",
            "两条路径按段比出来的公共前缀",
        ),
        (
            "batch-core/lib.rs",
            "name_of",
            "一项的键（序号 / 相对段）写成给人看的名字，不寻址",
        ),
        (
            "fonts.rs",
            "ruler_self_check",
            "自检那一句里的「几 / 几」，不是路径",
        ),
        (
            "cmd-wire/attachment.rs",
            "rel_of",
            "附件相对工作目录的落点 `.ccm-attach/<编号>/<原名>`：编号是本仓发的、原名交来前已验成恰好一段，不拼远端目录",
        ),
    ];
    sites_match(
        &[".push(b'/')", ".push('/')", "}/{"],
        DECLARED,
        "拼远端路径的地方",
    );
}

/// 三棵生产段里命中 `patterns` 任一形的 `(文件, 所在函数)` 与 `declared` 两向相等。
fn sites_match(patterns: &[&str], declared: &[(&str, &str, &str)], what: &str) {
    const FN_WORD: &str = "fn ";
    let repo = guard_core::addr::repo_root();
    let mut found: std::collections::BTreeSet<(String, String)> = Default::default();
    let mut files = 0usize;
    let trees = [
        (guard_core::addr::filewin_src_root(), ""),
        (
            repo.join("src/frontend/shell/src/filewin"),
            "shell/filewin/",
        ),
        (
            repo.join("src/common/filewin-contract/src"),
            "filewin-contract/",
        ),
        (repo.join("src/common/batch-core/src"), "batch-core/"),
        (repo.join("src/common/cmd-wire/src"), "cmd-wire/"),
    ];
    for (dir, label) in &trees {
        for (path, src) in guard_core::scan_tree_excluding(dir, &["rs"], &[]) {
            files += 1;
            let file = format!("{label}{}", path.file_name().unwrap().to_string_lossy());
            let prod = guard_core::production_code(&src);
            let mut current = String::new();
            for line in prod.lines() {
                if let Some(name) = fn_name_on(line, FN_WORD) {
                    current = name;
                }
                if patterns.iter().any(|n| guard_core::contains_word(line, n)) {
                    found.insert((file.clone(), current.clone()));
                }
            }
        }
    }
    assert!(
        files >= 16,
        "`filewin/` 只扫到 {files} 份 —— 遍历器坏了，下面那条会在空集上成立"
    );
    let want: std::collections::BTreeSet<(String, String)> = declared
        .iter()
        .map(|(f, n, _)| ((*f).to_string(), (*n).to_string()))
        .collect();
    assert_eq!(
        found,
        want,
        "{what}与登记表对不上。\n  多出来的（新写了一份）：{:?}\n  表里有、盘上没了的：{:?}",
        found.difference(&want).collect::<Vec<_>>(),
        want.difference(&found).collect::<Vec<_>>()
    );
}

/// 这一行是不是一个函数头；是的话回函数名。
fn fn_name_on(line: &str, fn_word: &str) -> Option<String> {
    let t = line.trim_start();
    let at = t.find(fn_word)?;
    // `fn ` 之前只许是可见性 / `async` / `const` 之类的词（不许是一段表达式）。
    let head = &t[..at];
    if !head.split_whitespace().all(|w| {
        matches!(
            w,
            "pub" | "pub(crate)" | "pub(super)" | "async" | "const" | "unsafe"
        )
    }) {
        return None;
    }
    let rest = &t[at + fn_word.len()..];
    let name: String = rest
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    (!name.is_empty()).then_some(name)
}

/// 🔴 **那台送来的文件时间窗口不换算**：生产代码里叫本机钟的 [`mtime_text`] 的地方 == 下面这张登记表（逐文件计数，两向）。
/// 登记的两处都是**这台窗口自己记下的时刻**：一件传输收尾于（`progress.rs`）· 保存于（`shell/edit.rs`：编辑页）。
/// 列表 · 搜索结果 · 属性 · 预览 · 同名冲突框两头 · 断线条「离线 · 采样于」的时刻照抄后端写好的字，谁把它们改回 `mtime_text(…)`，这里多出一处就红。
#[test]
fn only_this_machines_own_moments_go_through_the_local_clock() {
    const REGISTERED: &[(&str, usize)] = &[("edit.rs", 1), ("progress.rs", 1)];
    let mut got: Vec<(String, usize)> =
        guard_core::scan_tree_excluding(&guard_core::addr::filewin_src_root(), &["rs"], &[])
            .into_iter()
            .filter_map(|(path, raw)| {
                let prod = guard_core::production_code(&raw);
                // 定义那一份（`source.rs`）里的 `fn mtime_text(` 不算调用处。
                let n =
                    prod.matches("mtime_text(").count() - prod.matches("fn mtime_text(").count();
                (n > 0).then(|| (path.file_name().unwrap().to_string_lossy().to_string(), n))
            })
            .collect();
    got.sort();
    let want: Vec<(String, usize)> = REGISTERED
        .iter()
        .map(|(f, n)| ((*f).to_string(), *n))
        .collect();
    assert_eq!(
        got, want,
        "按本机钟画时间的地方与登记表对不上（那台送来的时间要照抄后端写好的字）"
    );
}

/// 复制详情（条带 §5.2）：对端拒了 ⇒ 那台后端写好的那份原样；通道这一跳没走通 ⇒ 窗口进程自己写（机器 · 命令 · 断在 · 码）。
#[test]
fn a_failure_carries_the_detail_the_peer_wrote_or_the_window_writes_its_own() {
    use comms_inward::chan::wire::{Body, CallError, HopFault, HopId, PeerFault, Reach};
    // 开窗种子交来的「本机」那一项（本进程只记一次；本文件只有这一条记它）。
    set_local_line("cc-monitor 9.9.9 (t) · Linux x86_64");
    let label = |k: &str| copy_text(k, &[]);
    let wrote = format!("{}：io_failed", label("detail.label.code"));
    let refused = CallError::Peer {
        why: PeerFault::Refused {
            body: Body(
                serde_json::to_vec(
                    &serde_json::json!({"code": "io_failed", "said": "m", "detail": wrote}),
                )
                .unwrap(),
            ),
        },
    };
    assert_eq!(
        detail_of(&Origin::named("devbox"), "files-commit-upload", &refused),
        wrote
    );
    let hop = CallError::Hop {
        at: HopId {
            idx: 1,
            tag: "open",
        },
        reach: Reach::NotSent,
        why: HopFault::Unreachable,
    };
    let d = detail_of(&Origin::named("devbox"), "files-ls", &hop);
    for want in [
        format!(
            "{}：devbox（{}）",
            label("detail.label.machine"),
            label("detail.value.notConnected")
        ),
        format!("{}：files-ls", label("detail.label.command")),
        format!("{}：1:open NotSent", label("detail.label.hop")),
        format!("{}：Unreachable", label("detail.label.code")),
        // 远端那台：窗口自己写的那份也带「本机」那一行（值是开窗种子交来的，同主界面）。
        format!(
            "{}：cc-monitor 9.9.9 (t) · Linux x86_64",
            label("detail.label.local")
        ),
    ] {
        assert!(d.contains(&want), "缺「{want}」：\n{d}");
    }
    assert!(d.starts_with(&label("detail.label.at")), "{d}");
    // 看本机时不带（出错的就是本机）。
    let here = detail_of(
        &Origin::named(comms_inward::origin::LOCAL),
        "files-ls",
        &hop,
    );
    assert!(
        !here.contains(&format!("{}：", label("detail.label.local"))),
        "{here}"
    );
    let own = failed_here(
        "x".into(),
        &Origin::named("devbox"),
        "files-ls",
        Some("boom"),
    );
    assert!(
        own.detail.contains(&format!(
            "{}：cc-monitor 9.9.9",
            label("detail.label.local")
        )),
        "{}",
        own.detail
    );
}

/// ［复制详情］只在有详情时出：复制出去的首行是屏上那一句，排法住 `copy_core::detail::one`。
#[test]
fn the_copy_body_exists_only_when_there_is_a_detail() {
    use crate::kit::detail_body;
    assert_eq!(detail_body("那一句", ""), None);
    assert_eq!(detail_body("那一句", "  \n"), None);
    assert_eq!(
        detail_body("那一句", "码：x"),
        Some(copy_core::detail::one("那一句", "码：x"))
    );
    assert!(detail_body("那一句", "码：x")
        .unwrap()
        .starts_with("那一句"));
}

/// 对端拒了、拒绝体却不是 JSON：句子只说被拒，那段原文不上句子、进复制详情的「原话」那一项。
#[test]
fn an_unreadable_refusal_keeps_its_body_out_of_the_sentence_and_in_the_detail() {
    use comms_inward::chan::wire::{Body, CallError, PeerFault};
    let refused = CallError::Peer {
        why: PeerFault::Refused {
            body: Body(b"<html>bad gateway</html>".to_vec()),
        },
    };
    let at = Origin::named("devbox");
    let s = comms_inward::chan::said::said(&refused, &at);
    assert!(!s.contains("html"), "{s}");
    let d = detail_of(&at, "files-ls", &refused);
    assert!(
        d.contains(&format!(
            "{}：<html>bad gateway</html>",
            copy_text("detail.label.raw", &[])
        )),
        "{d}"
    );
}

/// 合成后端：只记下每一趟**原样收到的字节**（不解），一律回 `{}`（这条判据只看发出去的那一半）。
struct RawLog(std::sync::Arc<std::sync::Mutex<Vec<(String, Vec<u8>)>>>);

impl comms_inward::chan::router::Backends for RawLog {
    fn call(
        &self,
        _origin: comms_inward::chan::wire::Origin,
        op: comms_inward::chan::wire::Op,
        payload: comms_inward::chan::wire::Body,
        _view: Option<serde_json::Value>,
        _left: std::time::Duration,
        _cancel: comms_inward::chan::wire::CancelToken,
    ) -> futures::future::BoxFuture<
        'static,
        Result<comms_inward::chan::wire::Body, comms_inward::chan::wire::CallError>,
    > {
        self.0
            .lock()
            .unwrap()
            .push((op.0.clone(), payload.0.clone()));
        Box::pin(async { Ok(comms_inward::chan::wire::Body(b"{}".to_vec())) })
    }

    fn subscribe(
        &self,
        _o: comms_inward::chan::wire::Origin,
        _k: comms_inward::chan::wire::Kind,
        _f: Option<comms_inward::chan::wire::Cursor>,
    ) -> futures::stream::BoxStream<'static, comms_inward::chan::wire::Item> {
        use futures::StreamExt as _;
        futures::stream::empty().boxed()
    }
}

/// 文件窗口问读侧那几条（列目录 · 算大小 · 读文本 · 搜索）发出去的**字节**：
/// 换形（`json!` 拼 → 按线上类型发）之前用旧代码跑出来钉成字面量，换形之后逐字节比。
/// 路径两形都走：合法 UTF-8 ⇒ 字符串；有损 ⇒ `{"b16": …}`。（属性框 · 预览两处在各自的窗口判据里钉。）
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_read_requests_the_window_sends_keep_their_wire_bytes() {
    let log = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let line = crate::find::testing::wire(std::sync::Arc::new(RawLog(log.clone())), 1 << 20);
    let o = Origin::named("R");
    let plain = RemotePath::plain("/srv/a b");
    let lossy = RemotePath::from_bytes(b"/srv/d\xff");
    for p in [&plain, &lossy] {
        let _ =
            list_via_backend_at(&line, &o, p.path(), LS_LIMIT, Sort::default(), None, None).await;
        let _ = crate::size::size_remote(&line, &o, &p.path()).await;
        let _ = crate::editor::read_text_at(&line, &o, p, 8388608).await;
    }
    let board = crate::find::SearchBoard::default();
    let asked = crate::find::Asked {
        query: "q".into(),
        under: Some(lossy.clone()),
        ..Default::default()
    };
    crate::find::fetch_more(board.clone(), line.clone(), o.clone(), 7, asked, 3).await;
    let got: Vec<String> = log
        .lock()
        .unwrap()
        .iter()
        .map(|(c, b)| format!("{c} {}", String::from_utf8_lossy(b)))
        .collect();
    let stream = board.stream().to_string();
    let want = [
        r#"files-ls {"limit":50000,"path":"/srv/a b","sort":{"by":"name"}}"#.to_string(),
        r#"files-size {"path":"/srv/a b"}"#.to_string(),
        r#"files-read-text {"max_bytes":8388608,"path":"/srv/a b"}"#.to_string(),
        r#"files-ls {"limit":50000,"path":{"b16":"2f7372762f64ff"},"sort":{"by":"name"}}"#
            .to_string(),
        r#"files-size {"path":{"b16":"2f7372762f64ff"}}"#.to_string(),
        r#"files-read-text {"max_bytes":8388608,"path":{"b16":"2f7372762f64ff"}}"#.to_string(),
        format!(
            r#"files-find {{"desc":false,"limit":100,"offset":3,"query":"q","seq":7,"sort":"relevance","stream":"{stream}","under":{{"b16":"2f7372762f64ff"}}}}"#
        ),
    ];
    assert_eq!(got, want, "发出去的字节变了");
}

/// 「那台连没连着」那条流的一格 ⇒ 窗口画成什么：monitor 说连着 · 在重连 · 一轮没连上照说；
/// 第 0 跳（窗口自己和 monitor 之间那对管子）断了 ⇒ 不是「重新连接中」（没有谁在重连），是和 monitor 断了。期望手写。
#[test]
fn a_gone_monitor_is_told_apart_from_a_reconnecting_machine() {
    use comms_inward::chan::wire::{HopFault, HopId, Item};
    let unseen = |idx: u8, tag: &'static str, why: HopFault| Item::Unseen {
        at: HopId { idx, tag },
        why,
    };
    assert_eq!(link_seen(&Item::Seen { from: None }), Some(LinkSeen::Up));
    assert_eq!(
        link_seen(&unseen(1, "open", HopFault::Dropped)),
        Some(LinkSeen::Reconnecting)
    );
    assert_eq!(
        link_seen(&unseen(1, "open", HopFault::Unreachable)),
        Some(LinkSeen::Down)
    );
    assert_eq!(
        link_seen(&unseen(0, "read", HopFault::Dropped)),
        Some(LinkSeen::Severed)
    );
    assert_eq!(
        link_seen(&unseen(0, "open", HopFault::Dropped)),
        Some(LinkSeen::Severed)
    );
}

/// 那台通不通读本机后端那台的成品（`changed/machine`，`key` ＝ 那台的名字）：别台只认说它的那一格、照它的状态画；
/// 本机后端那一条看得见 ⇒ 本机那台连着、不替别台说；看不见 ⇒ 两边都跟着断。期望手写。
#[test]
fn a_machines_link_is_read_from_its_state_product() {
    use comms_inward::chan::wire::{Body, HopFault, HopId, Item};
    let gpu = Origin::named("gpu");
    let cell = |key: &str, state: &str| Item::Frame {
        seq: 1,
        body: Body(
            serde_json::json!({"key": key, "body": {"state": state}})
                .to_string()
                .into_bytes(),
        ),
    };
    assert_eq!(machine_seen(&gpu, &cell("gpu", "up")), Some(LinkSeen::Up));
    assert_eq!(
        machine_seen(&gpu, &cell("gpu", "connecting")),
        Some(LinkSeen::Reconnecting)
    );
    assert_eq!(
        machine_seen(&gpu, &cell("gpu", "down")),
        Some(LinkSeen::Down)
    );
    assert_eq!(
        machine_seen(&gpu, &cell("other", "up")),
        None,
        "别台那一格被当成这台的"
    );
    assert_eq!(machine_seen(&gpu, &Item::Seen { from: None }), None);
    assert_eq!(
        machine_seen(&Origin::local(), &Item::Seen { from: None }),
        Some(LinkSeen::Up)
    );
    assert_eq!(machine_seen(&Origin::local(), &cell("gpu", "down")), None);
    let gone = Item::Unseen {
        at: HopId {
            idx: 1,
            tag: "open",
        },
        why: HopFault::Dropped,
    };
    assert_eq!(machine_seen(&gpu, &gone), Some(LinkSeen::Reconnecting));
}

/// 一趟命令没成、断在第 0 跳（窗口与 cc-monitor 之间那对管子）⇒ 那一句说与 cc-monitor 断开，不说那台离线；
/// 断在后面那几跳 ⇒ 照通道那一句（那台离线）。期望手写。
#[test]
fn a_call_cut_at_the_monitor_pipe_is_not_said_as_the_machine_offline() {
    use comms_inward::chan::wire::{CallError, HopFault, HopId, Reach};
    let at = Origin::named("devbox");
    let hop = |idx: u8, reach: Reach, why: HopFault| CallError::Hop {
        at: HopId { idx, tag: "write" },
        reach,
        why,
    };
    assert_eq!(
        said_here(&hop(0, Reach::NotSent, HopFault::Dropped), &at),
        copy_text("rsFilewinSource.hop.severed", &[])
    );
    assert_eq!(
        said_here(&hop(0, Reach::NotSent, HopFault::Unreachable), &at),
        copy_text("rsFilewinSource.hop.severed", &[])
    );
    assert_eq!(
        said_here(&hop(0, Reach::Unknown, HopFault::Dropped), &at),
        copy_text("rsFilewinSource.hop.severedUnknown", &[])
    );
    assert_eq!(
        said_here(&hop(1, Reach::NotSent, HopFault::Dropped), &at),
        copy_text("rsChanSaid.hop.remoteDown", &[("machine", "devbox")])
    );
}

/// 点不点得进去只照那台画成文件夹的那一格（`class`，同手机 `Files.kt::entryOf`）：
/// `kind` · `link_dir` 说是目录、`class` 说不是 ⇒ 不进；`class` 是文件夹的链接 ⇒ 进。
#[test]
fn a_row_opens_as_a_directory_only_when_the_backend_drew_it_as_a_folder() {
    let one = |v: serde_json::Value| entry(&v).expect("这一条该解得出来");
    let dir_not_folder = one(
        serde_json::json!({ "path": "/a/d", "shown": "/a/d", "name": "d", "kind": "dir", "class": "other", "type_text": "" }),
    );
    assert!(!dir_not_folder.opens_as_dir(), "class 不是文件夹却点得进去");
    let link_dir_not_folder = one(
        serde_json::json!({ "path": "/a/l", "shown": "/a/l", "name": "l", "kind": "symlink", "link_dir": true, "class": "link", "type_text": "" }),
    );
    assert!(!link_dir_not_folder.opens_as_dir());
    let folder_link = one(
        serde_json::json!({ "path": "/a/m", "shown": "/a/m", "name": "m", "kind": "symlink", "link_dir": true, "class": "folder", "type_text": "" }),
    );
    assert!(folder_link.opens_as_dir(), "那台画成文件夹的链接点不进去");
}

/// 进一个目录（手上没有记号）：先只要排好的头一窗（`range` 0..`FIRST_PAGE`），头上的总数比这一窗多 ⇒ 同一趟接着带那一窗的记号
/// 要整份（不带 `range`）；两趟之后手上是整份。两万项的目录首屏只等那一窗。
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn entering_a_directory_asks_the_first_window_then_the_rest_with_its_token() {
    use crate::find::testing::{synth_fs, window_on, wire_up, Declared, FakeBackend};
    const CMD_LS: &str = <cmd_wire::files::LsReq as cmd_wire::Call>::NAME;
    let root = format!("/srv/ccm-filewin-page-{}", std::process::id());
    synth_fs::remove_all(&root);
    let n = crate::source::FIRST_PAGE as usize + 3;
    for i in 0..n {
        synth_fs::write(format!("{root}/f{i:04}.txt"), b"x");
    }
    let wired = wire_up(
        "source-page",
        FakeBackend::new(&[CMD_LS], Declared::default()),
    )
    .await;
    let mut w = window_on(&wired, "/");
    w.navigate_to(root.clone());
    while w.listing.is_loading() {
        tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    }
    let rows = w.listing.rows.lock().unwrap().len();
    let asks: Vec<serde_json::Value> = wired
        .log
        .lock()
        .unwrap()
        .iter()
        .filter(|r| r["cmd"].as_str() == Some(CMD_LS))
        .map(|r| r["args"].clone())
        .collect();
    synth_fs::remove_all(&root);
    assert_eq!(rows, n, "两趟之后手上该是整份");
    assert_eq!(asks.len(), 2, "该是头一窗 ＋ 余下那一趟：{asks:?}");
    assert_eq!(
        (asks[0].get("range"), asks[0].get("held")),
        (
            Some(&serde_json::json!({"from": 0, "limit": crate::source::FIRST_PAGE})),
            None
        ),
        "头一趟只要头一窗、不带记号"
    );
    assert!(
        asks[1].get("range").is_none() && asks[1]["held"].is_string(),
        "第二趟带着头一窗的记号要整份：{}",
        asks[1]
    );
}

/// 一窗 ＋ 头（总数照整份）的回包。
fn window_reply(names: &[&str], hidden: &[&str], total: u32) -> cmd_wire::files::LsReply {
    let rows: Vec<cmd_wire::files::LsEntry> = names
        .iter()
        .map(|n| {
            let mut e = serde_json::from_value::<cmd_wire::files::LsEntry>(serde_json::json!({
                "path": format!("/d/{n}"), "shown": format!("/d/{n}"), "name": n, "kind": "file",
                "class": "other", "type_text": ""
            }))
            .unwrap();
            e.hidden = hidden.contains(n);
            e
        })
        .collect();
    crate::find::testing::ls_window(
        total,
        rows,
        crate::find::testing::plain_head(total as usize),
    )
}

/// 余下那一趟只在「还是这一趟、手上那一窗没满」时要：整份已到手 ⇒ 不要；中间换了目录（号变了）⇒ 不要。
#[test]
fn the_rest_of_a_directory_is_asked_only_while_the_window_still_shows_that_first_page() {
    use crate::shell::listing::{store_listed_if_current, Listing};
    let l = Listing::default();
    let mine = l.start();
    assert!(store_listed_if_current(
        &l,
        mine,
        Ok(window_reply(&["a", "b"], &[], 5))
    ));
    assert!(l.follow_on(mine).is_some(), "五项只到了两项，该接着要");
    let l = Listing::default();
    let mine = l.start();
    assert!(store_listed_if_current(
        &l,
        mine,
        Ok(window_reply(&["a", "b"], &[], 2))
    ));
    assert!(l.follow_on(mine).is_none(), "整份已到手，不该再要");
    let l = Listing::default();
    let mine = l.start();
    assert!(store_listed_if_current(
        &l,
        mine,
        Ok(window_reply(&["a", "b"], &[], 5))
    ));
    l.invalidate();
    assert!(
        l.follow_on(mine).is_none(),
        "换了目录，上一个目录余下的不该再要"
    );
}

/// 头一窗落地、余下那一趟还没发出去的那一下：列表仍在加载（不在两趟之间闪成「列完了」）；不要余下的了 ⇒ 还回去、列完。
#[test]
fn the_listing_stays_loading_between_the_first_window_and_the_rest() {
    use crate::shell::listing::{store_listed_if_current, Listing};
    let l = Listing::default();
    let mine = l.start();
    l.hold_for_rest();
    assert!(store_listed_if_current(
        &l,
        mine,
        Ok(window_reply(&["a", "b"], &[], 5))
    ));
    assert!(l.is_loading(), "头一窗落了地、余下那一趟还没发，就说列完了");
    l.release_rest();
    assert!(!l.is_loading());
}

/// 隐藏照回包那一格（后端判）：名字点开头而那一格说不是的照常显示，那一格说是的收起；切回来插回原处。
#[test]
fn hidden_rows_follow_the_backends_flag_not_the_name() {
    use crate::shell::listing::{store_listed_if_current, Listing};
    let l = Listing::default();
    let mine = l.start();
    assert!(store_listed_if_current(
        &l,
        mine,
        Ok(window_reply(&[".keep", "a", "veiled"], &["veiled"], 3))
    ));
    let names = |l: &Listing| -> Vec<String> {
        l.rows
            .lock()
            .unwrap()
            .iter()
            .map(|r| r.name.clone())
            .collect()
    };
    l.set_show_hidden(false);
    assert_eq!(names(&l), [".keep", "a"]);
    l.set_show_hidden(true);
    assert_eq!(names(&l), [".keep", "a", "veiled"]);
}
