use super::*;

/// 夹具仓里作业外写一份树况（`tests/scripts/tree-facts.sh`，基线读它）：交给调度之前本机那一下。
fn tree_facts(d: &std::path::Path) {
    let o = std::process::Command::new("bash")
        .arg(addr::repo_root().join("tests/scripts/tree-facts.sh"))
        .current_dir(d)
        .env_remove("DEVSCHED_JOB")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .env_remove("GIT_COMMON_DIR")
        .output()
        .expect("起 tree-facts.sh");
    assert!(
        o.status.success(),
        "夹具仓里写树况没成：{}",
        String::from_utf8_lossy(&o.stderr)
    );
}

/// `scan_tree!` 收整棵树：在带 `..` 的根上（串里那一段与 `file!()` 同形）结果也与 [`walk_tree`] 相等。
#[test]
fn scan_tree_returns_the_whole_tree_even_on_a_root_spelled_with_dotdot() {
    let here = std::path::Path::new(file!());
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .find(|a| a.join(here).is_file())
        .expect("从包目录往上找得到 `file!()` 指的那份文件");
    let root = base.join(here.parent().expect("file!() 有父目录"));
    let want: Vec<_> = walk_tree(&root, &["rs"])
        .into_iter()
        .map(|(p, _)| p)
        .collect();
    let got: Vec<_> = scan_tree!(&root, &["rs"])
        .into_iter()
        .map(|(p, _)| p)
        .collect();
    assert!(
        want.iter().any(|p| p.ends_with("lib_tests.rs")),
        "遍历没收到 lib_tests.rs，本条此刻不携带信息：{want:?}"
    );
    assert_eq!(
        got, want,
        "`scan_tree!` 与 `walk_tree` 在根 {root:?} 上收到的文件不同"
    );
}

/// 读内容的遍历与只列路径的遍历跳过同一批目录：依赖目录（按名字认）与构建目录（按 `CACHEDIR.TAG` 认）两边都不进。
#[test]
fn both_walkers_skip_the_same_directories() {
    let d = std::env::temp_dir().join(format!("gcore-skip-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    for sub in ["keep", "node_modules", "build-out"] {
        std::fs::create_dir_all(d.join(sub)).expect("建临时目录");
        std::fs::write(d.join(sub).join("x.rs"), "fn x() {}\n").expect("写夹具");
    }
    std::fs::write(
        d.join("build-out").join("CACHEDIR.TAG"),
        "Signature: 8a477f597d28d172789f06886806bc55\n",
    )
    .expect("写夹具");
    let read: Vec<String> = walk_tree(&d, &["rs"])
        .into_iter()
        .map(|(p, _)| {
            p.strip_prefix(&d)
                .expect("在根下")
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    let listed = files_by_extension(&d, "rs");
    let _ = std::fs::remove_dir_all(&d);
    assert_eq!(
        read,
        vec!["keep/x.rs".to_string()],
        "读内容的遍历进了不该进的目录"
    );
    assert_eq!(listed, read, "两种遍历跳过的目录不同");
}

/// [`baseline_text`]：临时仓里 main 上名单 3 行、分支上提交成 5 行 ⇒ 读回 3 行那一版；基线上没有的路径 ⇒ `None`；
/// 没有 main ⇒ `Err`（读不到基线不许当成过）。
#[test]
fn baseline_text_reads_the_fork_point_version() {
    let d = std::env::temp_dir().join(format!("gcore-base-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("建临时目录");
    let git = |args: &[&str]| {
        let ok = std::process::Command::new("git")
            .current_dir(&d)
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .expect("起 git")
            .status
            .success();
        assert!(ok, "git {args:?} 失败");
    };
    git(&["init", "-q", "-b", "main"]);
    std::fs::write(d.join("list.tsv"), "a\nb\nc\n").expect("写夹具");
    git(&["add", "list.tsv"]);
    git(&["commit", "-q", "-m", "base"]);
    git(&["checkout", "-q", "-b", "work"]);
    std::fs::write(d.join("list.tsv"), "a\nb\nc\nd\ne\n").expect("写夹具");
    git(&["commit", "-q", "-am", "grow"]);
    tree_facts(&d);
    let got = baseline_text(&d, "list.tsv");
    let absent = baseline_text(&d, "new.tsv");
    git(&["branch", "-q", "-m", "main", "old"]);
    tree_facts(&d);
    let no_main = baseline_text(&d, "list.tsv");
    let _ = std::fs::remove_dir_all(&d);
    assert_eq!(
        got,
        Ok(Some("a\nb\nc\n".to_string())),
        "读回的不是分叉点那一版"
    );
    assert_eq!(absent, Ok(None), "基线上没有的路径要回 None");
    assert!(no_main.is_err(), "没有 main 时要回 Err，实得 {no_main:?}");
}

/// [`baseline_stock_list`]：分支上把名单里那份文件挪了家、名单跟着换住址 ⇒ 基线里的旧住址照改名换成新住址，
/// 不算新增；换了住址又加了数 ⇒ 仍算长。
#[test]
fn baseline_stock_list_follows_renames() {
    let d = std::env::temp_dir().join(format!("gcore-rename-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("old")).expect("建临时目录");
    let git = |args: &[&str]| {
        let ok = std::process::Command::new("git")
            .current_dir(&d)
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .expect("起 git")
            .status
            .success();
        assert!(ok, "git {args:?} 失败");
    };
    git(&["init", "-q", "-b", "main"]);
    std::fs::write(d.join("old/a.rs"), "fn a() {}\n// 一行\n// 两行\n").expect("写夹具");
    std::fs::write(d.join("list.tsv"), "old/a.rs\t2\n").expect("写夹具");
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "base"]);
    git(&["checkout", "-q", "-b", "work"]);
    std::fs::create_dir_all(d.join("new")).expect("建目录");
    git(&["mv", "old/a.rs", "new/a.rs"]);
    std::fs::write(d.join("list.tsv"), "new/a.rs\t2\n").expect("写夹具");
    git(&["commit", "-q", "-am", "move"]);
    tree_facts(&d);
    let base = baseline_stock_list(&d, "list.tsv");
    let _ = std::fs::remove_dir_all(&d);
    let base = base.expect("读得到基线").expect("基线上有这份名单");
    let same = parse_stock_list("now", "new/a.rs\t2\n");
    let more = parse_stock_list("now", "new/a.rs\t3\n");
    assert_eq!(
        stock_list_grown_past_baseline(&same, &base),
        Vec::<String>::new(),
        "挪了家、名单换住址不该算新增：基线读成 {base:?}"
    );
    assert_eq!(
        stock_list_grown_past_baseline(&more, &base).len(),
        1,
        "换了住址又加了数，仍要算长"
    );
}

/// [`baseline_stock_list`]：一个提交里原样挪家，后来又大改到两头相似度不到一半、再挪一次家
/// ⇒ 分叉点与现在两头比认不出改名，顺着逐个提交的改名链认得出，旧住址照样换成最后的新住址。
#[test]
fn baseline_stock_list_follows_a_rename_chain_past_a_rewrite() {
    let d = std::env::temp_dir().join(format!("gcore-chain-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("old")).expect("建临时目录");
    let git = |args: &[&str]| {
        let ok = std::process::Command::new("git")
            .current_dir(&d)
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .expect("起 git")
            .status
            .success();
        assert!(ok, "git {args:?} 失败");
    };
    let lines = |tag: &str| {
        (0..40)
            .map(|i| format!("// {tag} 第 {i} 行\n"))
            .collect::<String>()
    };
    git(&["init", "-q", "-b", "main"]);
    std::fs::write(d.join("old/a.rs"), lines("旧")).expect("写夹具");
    std::fs::write(d.join("list.tsv"), "old/a.rs\t2\n").expect("写夹具");
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "base"]);
    git(&["checkout", "-q", "-b", "work"]);
    std::fs::create_dir_all(d.join("mid")).expect("建目录");
    git(&["mv", "old/a.rs", "mid/a.rs"]);
    git(&["commit", "-q", "-m", "move"]);
    std::fs::write(d.join("mid/a.rs"), lines("新")).expect("写夹具");
    git(&["commit", "-q", "-am", "rewrite"]);
    std::fs::create_dir_all(d.join("new")).expect("建目录");
    git(&["mv", "mid/a.rs", "new/a.rs"]);
    std::fs::write(d.join("list.tsv"), "new/a.rs\t2\n").expect("写夹具");
    git(&["commit", "-q", "-am", "move again"]);
    tree_facts(&d);
    let base = baseline_stock_list(&d, "list.tsv");
    let _ = std::fs::remove_dir_all(&d);
    let base = base.expect("读得到基线").expect("基线上有这份名单");
    assert_eq!(
        base,
        parse_stock_list("want", "new/a.rs\t2\n"),
        "改名链没串上：基线读成 {base:?}"
    );
}

/// ★ 明写名单**真的摘得掉** —— [`scan_tree_excluding`] 的正控。
#[test]
fn a_named_exclusion_actually_drops_that_file() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let files = scan_tree_excluding(&root, &["rs"], &["common/guard-core/src/lib.rs"]);
    assert!(
        !files.iter().any(|(p, _)| p.ends_with("lib.rs")) && !files.is_empty(),
        "明写名单没把 `lib.rs` 摘掉（或把别的也摘了），实得 {:?}",
        files.iter().map(|(p, _)| p).collect::<Vec<_>>()
    );
    // 对照组：名单为空 ⇒ 它必须回来（否则上面那个「为空」是遍历坏了）。
    assert!(
        scan_tree_excluding(&root, &["rs"], &[])
            .iter()
            .any(|(p, _)| p.ends_with("lib.rs")),
        "名单为空时 `lib.rs` 仍然不在结果里 —— 遍历坏了，上一格的「为空」是假信号"
    );
}

/// 🔴 **名单摘不到东西就当场红。**
///
/// 排除悄悄失效之后，被排除的那份会**回到人群里**，而判据在自己的登记表或散文里
/// 找到自己 ⇒ 恒绿，读起来和「真的没有违规」一模一样。
#[test]
fn an_exclusion_that_matches_nothing_is_a_hard_error() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let err = std::panic::catch_unwind(|| {
        scan_tree_excluding(&root, &["rs"], &["common/guard-core/src/gone.rs"]);
    });
    assert!(
        err.is_err(),
        "名单上写了一个盘上没有的文件，本函数却一声不吭 —— \
             排除悄悄失效时看起来和没排除一模一样"
    );
}

/// 摘除的后缀比**断在路径分量边界上**：`a-src/lib.rs` 不许被当成 `src/lib.rs`。
///
/// 松匹配的后果是**摘多了**：多摘一份不是调用者的源码，判据的人群悄悄小一份而照样绿。
#[test]
fn the_exclusion_suffix_is_anchored_at_a_path_component_boundary() {
    assert!(path_suffix_matches("/repo/x/src/lib.rs", "src/lib.rs"));
    assert!(path_suffix_matches("src/lib.rs", "src/lib.rs"));
    assert!(
        !path_suffix_matches("/repo/x/a-src/lib.rs", "src/lib.rs"),
        "松匹配把 `a-src/lib.rs` 也认成了 `src/lib.rs` —— 那会摘掉一份不是调用者的源码"
    );
}

/// 坑 2 的回归钉：测试模块在**文件中段**时，它后面的生产代码必须留下。
#[test]
fn keeps_production_code_that_follows_a_mid_file_test_module() {
    let src = "fn a() {}\n#[cfg(test)]\nmod some_tests {\n    fn t() {}\n}\nfn b() {}\n";
    let prod = production_source(src);
    assert!(prod.contains("fn a()"), "前半段丢了：{prod:?}");
    assert!(
        prod.contains("fn b()"),
        "**测试模块之后的生产代码被砍掉了** —— 这正是「第一个锚点之后全砍」的病：{prod:?}"
    );
    assert!(!prod.contains("fn t()"), "测试段没剥掉：{prod:?}");
}

/// ★ U8a-2a 追加：把 monitor 侧那个便宜近似与本剥法**摆在同一份输入上对照**。
///
/// 输入照抄 `stream_source/` 的形状：第一个测试模块在中段，真正要扫的生产代码在它**后面**。
/// 近似做法会把后半段整个漏掉 —— 这条把「为什么要有这个 crate」变成一句可执行的话。
#[test]
fn the_cheap_split_approximation_would_lose_the_later_production_code() {
    let src = "fn early() {}\n#[cfg(test)]\nmod early_tests {\n    fn t() {}\n}\n\
                   fn parse_frame() { let _ = 0; }\n";
    let cheap = src.split("\n#[cfg(test)]").next().unwrap_or(src);
    assert!(
        !cheap.contains("fn parse_frame()"),
        "近似做法居然没漏 —— 那这条对照失去意义，检查夹具形状"
    );
    let good = production_source(src);
    assert!(
        good.contains("fn parse_frame()"),
        "本剥法也漏了后半段，那它不比近似强：{good:?}"
    );
    assert!(!good.contains("fn t()"), "测试段没剥掉：{good:?}");
}

/// 坑 1 的回归钉：模块名不叫 `tests` 也必须被剥掉。
#[test]
fn strips_test_modules_whose_name_is_not_tests() {
    let src = "fn a() {}\n#[cfg(test)]\nmod stream_flag_tests {\n    fn t() {}\n}\n";
    let prod = production_source(src);
    assert!(
        !prod.contains("fn t()"),
        "只认 `mod tests` 的老毛病还在：{prod:?}"
    );
}

/// ★ Phase D 审计逮出的那条：`#[cfg(test)] mod x;`（**无花括号体的声明**）不许被当成
/// 测试模块 —— 否则「列 0 的右大括号」会一路吞到下一个顶层 item 的收尾，把中间的生产代码
/// 全部丢掉。这条回归钉直接照着真实病灶写（backend `main.rs` 里 `mod guard_support;` 的形状）。
///
/// ⚠ 夹具**必须写成单行 `\n` 转义**，不能用带真实换行的多行字符串 ——
/// 否则夹具里那些列 0 的右大括号会在本文件被 `this_crate_strips_clean` 扫到时
/// 提前触发收尾，让本模块自己的测试段漏进「生产段」。
/// （**实测过**：第一版就是多行写法，当场把那条自检打红、漏 4 个测试属性。
///  那条自检因此也证明了自己不是安慰剂。）
#[test]
fn a_bodyless_cfg_test_mod_declaration_swallows_nothing() {
    let src = "#[cfg(test)]\nmod helper;\nconst KEEP_ME: u8 = 1;\n\
                   fn important() {\n    let _ = 0;\n}\n\
                   #[cfg(test)]\nmod tests {\n    fn t() {}\n}\nfn after() {}\n";
    let prod = production_source(src);
    for keep in [
        "mod helper;",
        "const KEEP_ME",
        "fn important()",
        "fn after()",
    ] {
        assert!(
            prod.contains(keep),
            "`{keep}` 被吞了 —— 无体 mod 声明又被当成测试模块了：{prod:?}"
        );
    }
    assert!(!prod.contains("fn t()"), "真测试模块没剥掉：{prod:?}");
}

/// ★ U8a-2a 逮出的那条：`#[cfg(all(test, target_os = "linux"))]` 也是测试模块。
///
/// 病灶原样照抄当年 `session_map.rs` 那个 Linux 判活测试模块（U7d 加的；已随那份判活删了）：只认逐字 `#[cfg(test)]`
/// 的锚点会漏掉它，那 5 个 `#[test]` 就留在「生产段」里了。
#[test]
fn strips_test_modules_behind_a_compound_cfg() {
    let src = "fn a() {}\n#[cfg(all(test, target_os = \"linux\"))]\nmod linux_liveness {\n    fn t() {}\n}\nfn b() {}\n";
    let prod = production_source(src);
    assert!(
        !prod.contains("fn t()"),
        "复合 cfg 的测试模块没剥掉：{prod:?}"
    );
    assert!(prod.contains("fn b()"), "后面的生产代码丢了：{prod:?}");
}

/// ★ 反向：**不含 `test` 的 cfg 一律不许剥**。
///
/// 放宽锚点最容易引进来的新 bug 就是这个 —— 平台 cfg 满地都是，
/// 误剥一条就是把一整段生产代码从扫描面里抹掉。
#[test]
fn a_platform_cfg_module_is_never_mistaken_for_a_test_module() {
    let src = "#[cfg(all(unix, not(target_os = \"linux\")))]\nmod bsd_impl {\n    fn keep_me() {}\n}\nfn after() {}\n";
    let prod = production_source(src);
    assert!(
        prod.contains("fn keep_me()"),
        "平台模块被当测试段剥了：{prod:?}"
    );
    assert!(prod.contains("fn after()"), "后面的也丢了：{prod:?}");
    // `feature = "test-utils"` 里的 `test` 不是独立标识符。
    assert!(!cfg_is_test_only("#[cfg(feature = \"test-utils\")]"));
    assert!(cfg_is_test_only("#[cfg(test)]"));
    assert!(cfg_is_test_only("#[cfg(all(test, target_os = \"linux\"))]"));
    assert!(!cfg_is_test_only(
        "#[cfg(all(unix, not(target_os = \"linux\")))]"
    ));
}

/// 多个测试模块要逐个剥。
#[test]
fn strips_every_test_module_not_just_the_first() {
    let src = "fn a() {}\n#[cfg(test)]\nmod m1 {\n    fn t1() {}\n}\nfn b() {}\n\
                   #[cfg(test)]\nmod m2 {\n    fn t2() {}\n}\nfn c() {}\n";
    let prod = production_source(src);
    for keep in ["fn a()", "fn b()", "fn c()"] {
        assert!(prod.contains(keep), "{keep} 丢了：{prod:?}");
    }
    for drop in ["fn t1()", "fn t2()"] {
        assert!(!prod.contains(drop), "{drop} 没剥掉：{prod:?}");
    }
}

/// 剥注释：解释性散文里的字面量不许喂饱守卫。
#[test]
fn strips_line_comments_so_prose_cannot_feed_a_guard() {
    let src = "// 这里说明为什么不许 forbidden_token\nfn a() { let _ = 0; }\n";
    let prod = production_code(src);
    assert!(!prod.contains("forbidden_token"), "注释没剥掉：{prod:?}");
    assert!(prod.contains("fn a()"), "生产代码被剥掉了：{prod:?}");
}

/// ★★ **行尾注释不许再喂饱存在型判据**。
///
/// 语料是本仓退出臂那一刀的最小形（09-01 现打过真值：改之前门禁七格一个数不动）：
/// 真调用被换掉、只在**行尾注释**里留下原来那句 —— 生产上功能没了，判据却绿。
#[test]
fn a_trailing_comment_can_no_longer_feed_an_existence_guard() {
    let holed = "fn exit() {\n    let _ = h.current_pid(); // h.stop();\n}\n";
    let prod = production_code(holed);
    assert!(
        !prod.contains(".stop()"),
        "行尾注释把 `.stop()` 带进了生产文本 —— 那正是「功能抽走、判据照绿」那个洞：{prod:?}"
    );
    // 非空对照：真调用还在时**必须**读得到（不然上面那条可能只是「什么都读不到」）。
    let real = "fn exit() {\n    h.stop(); // 勾了才收；缺省不收见 C8③\n}\n";
    assert!(
        production_code(real).contains(".stop()"),
        "真调用被误剥了 —— 这是拿假阳换真阳（铁律 18）"
    );
}

/// 🔴 `strip_comment_lines` 头注给「不剥行尾」写的理由是
/// 「按第一个 `//` 截断会砍坏 `\"http://host\"`」——
/// 本条钉住：新剥法**没有**落进那个坑，两侧都断。
#[test]
fn a_double_slash_inside_a_string_literal_is_not_a_comment() {
    let src = "fn a() {\n    let u = \"http://host/x\"; // 真注释在这儿\n}\n";
    let prod = production_code(src);
    assert!(
        prod.contains("\"http://host/x\""),
        "字符串字面量被当成注释砍掉了：{prod:?}"
    );
    assert!(
        !prod.contains("真注释"),
        "那一行真正的行尾注释没被剥掉：{prod:?}"
    );
}

/// 一个 `'\"'` 字符字面量不许把状态机整段带偏（此后所有 `//` 都被当成字符串内容）。
#[test]
fn a_quote_char_literal_does_not_derail_the_scanner() {
    let src = "fn a() {\n    if c == '\"' { let _ = 0; } // 尾注释\n}\n";
    let prod = production_code(src);
    assert!(!prod.contains("尾注释"), "字符字面量把剥法带瞎了：{prod:?}");
    assert!(
        prod.contains("if c == '\"'"),
        "字符字面量本身被砍了：{prod:?}"
    );
}

/// 保守边界的**正面兑现**：raw string 与跨行字符串里的 `//` 一个字都不许动。
///
/// 这两种情形上的洞**仍然开着**（[`strip_trailing_comments`] 头注逐条写了）——
/// 本条钉的不是「洞关了」，是「**没有为了关洞去砍字符串**」。
#[test]
fn raw_and_multiline_strings_are_left_alone() {
    let raw = "fn a() {\n    let s = r#\"keep // this\"#;\n}\n";
    assert!(
        production_code(raw).contains("keep // this"),
        "raw string 里的 `//` 被当注释砍了：{:?}",
        production_code(raw)
    );
    let multi = "fn a() {\n    let s = \"first\n    second // still inside\";\n}\n";
    assert!(
        production_code(multi).contains("second // still inside"),
        "跨行字符串里的 `//` 被当注释砍了：{:?}",
        production_code(multi)
    );
}

// ══════════════════════════════════════════════════════════════════
// 块注释那一半
// ══════════════════════════════════════════════════════════════════

/// ★★ **正题**：多行块注释不许再喂饱存在型判据。
///
/// 形状照 09-04 在 `local_backend_host.rs` 幂等门上现打的那一刀：真代码包进
/// `/*` `*/`（两个符号各占一行 —— 编辑器「注释掉这几行」的默认产物）、换一个桩值。
/// 改之前 monitor 侧 **1275 条全绿 0 失败**，而生产上那道门已经没了。
#[test]
fn a_block_comment_can_no_longer_feed_an_existence_guard() {
    let holed = "fn start() {\n    /*\n    if g.is_some() {\n        return Already;\n    }\n    */\n    let _shim = g.is_some();\n}\n";
    let prod = production_code(holed);
    assert!(
        !prod.contains("return Already"),
        "块注释把真代码带进了生产文本 —— 那正是「功能抽走、判据照绿」那个洞：{prod:?}"
    );
    assert!(
        !prod.contains("if g.is_some() {"),
        "块注释里的 `if g.is_some() {{` 仍被数进生产段：{prod:?}"
    );
    // 非空对照：真代码还在时**必须**读得到（不然上面两条可能只是「什么都读不到」）。
    let real = "fn start() {\n    if g.is_some() {\n        return Already;\n    }\n}\n";
    assert!(
        production_code(real).contains("return Already"),
        "真代码被误剥了 —— 这是拿假阳换真阳（铁律 18）"
    );
}

/// 误伤一：**字符串字面量里的 `/*` 不是注释**。
///
/// 语料取自本仓真形：`shared_crate_registry.rs` 里逐字有 `crates/*/Cargo.toml`
/// 与 `src/shared/**`，`relay/server.rs` 里有 shell 的 `${rest%%/*}`。
#[test]
fn a_block_open_inside_a_string_literal_is_not_a_comment() {
    let src = "fn a() {\n    let g = \"crates/*/Cargo.toml\";\n    let h = \"src/shared/** files\";\n    keep_me();\n}\n";
    let prod = production_code(src);
    assert!(
        prod.contains("\"crates/*/Cargo.toml\""),
        "串里的 `/*` 被当成块注释开头：{prod:?}"
    );
    assert!(
        prod.contains("keep_me()"),
        "串里那个 `/*` 把它后面的真代码吃掉了 —— 这正是「剥狠了」那一格：{prod:?}"
    );
}

/// 误伤一的**变体**：`'\"'` 这种字符字面量不许把串状态整段带偏。
///
/// 实测语料：`shared_crate_registry_tests.rs::shared_crate_names` 里的 `.trim_end_matches('\"')`
/// —— 不掩码的话该文件扫到末尾深度停在 **5**，后面大片真代码会被当注释抹掉。
#[test]
fn a_quote_char_literal_does_not_derail_the_block_scanner() {
    let src = "fn a() {\n    let v = x.trim_end_matches('\"').to_string();\n    let g = \"crates/*/Cargo.toml\";\n    keep_me();\n}\n";
    assert!(
        block_comment_model_holds(src),
        "`'\"'` 把块注释词法带瞎了（走了兜底）"
    );
    assert!(
        production_code(src).contains("keep_me()"),
        "真代码被误剥了：{:?}",
        production_code(src)
    );
}

/// 误伤二：**嵌套块注释**要吃到最外层那个 `*/`，不是第一个。
#[test]
fn nested_block_comments_are_consumed_to_the_outer_close() {
    let src = "fn a() {\n    /* 外 /* 内 */ 还在注释里 hidden_token */\n    keep_me();\n}\n";
    let prod = production_code(src);
    assert!(
        !prod.contains("hidden_token"),
        "嵌套只吃到第一个 `*/`：{prod:?}"
    );
    assert!(prod.contains("keep_me()"), "嵌套吃过头了：{prod:?}");
}

/// 误伤三：**`/**` 与 `/*!` 文档注释**是散文，与 `///` 同等对待 —— 剥掉。
/// 附两个退化形 `/**/` 与 `/***/`（它们必须**恰好**收口，不许多吃一格）。
#[test]
fn block_doc_comments_are_prose_and_two_degenerate_forms_close_exactly() {
    let doc = "/** 这里说明为什么不许 forbidden_token */\nfn a() { keep_me(); }\n";
    let prod = production_code(doc);
    assert!(
        !prod.contains("forbidden_token"),
        "块文档注释没剥掉：{prod:?}"
    );
    assert!(
        prod.contains("keep_me()"),
        "块文档注释吃掉了真代码：{prod:?}"
    );
    for degenerate in [
        "fn a() { /**/ keep_me(); }\n",
        "fn a() { /***/ keep_me(); }\n",
    ] {
        assert!(
            production_code(degenerate).contains("keep_me()"),
            "`{degenerate}` 这个退化形没有恰好收口：{:?}",
            production_code(degenerate)
        );
    }
}

/// 误伤四：**行注释里的 `/*` 不开块** —— 否则一句散文能吃掉它后面整份文件。
#[test]
fn a_block_open_inside_a_line_comment_does_not_swallow_the_file() {
    let src = "fn a() {\n    let _ = 0; // 见 /* 那一段\n    keep_me();\n}\n";
    assert!(
        production_code(src).contains("keep_me()"),
        "行注释里的 `/*` 开了块、把后面的真代码吃了：{:?}",
        production_code(src)
    );
}

/// 误伤五：**跨行原始串内部**一个字都不许动。
///
/// 这条不是防御性编程 —— 语料是本仓 `relay/server_tests.rs::STUB_LAUNCHER` 那段 shell 的最小形，
/// 里面逐字有一个 `/*`（`${rest%%/*}`）和一个 `*/`（`${rest#*/}`）。
/// 按「含 `r#` 的**那一行**整行不动」的便宜办法，中间这两行会被当块注释抹掉 18 个字节，
/// 而它们是真的字符串内容。
#[test]
fn a_multiline_raw_string_holding_shell_globs_is_left_alone() {
    let src = "const S: &str = r#\"#!/usr/bin/env bash\nhostport=${rest%%/*}\npath=/${rest#*/}\nhost=${hostport%%:*}\n\"#;\nfn a() { keep_me(); }\n";
    let prod = production_code(src);
    assert!(
        prod.contains("hostport=${rest%%/*}") && prod.contains("path=/${rest#*/}"),
        "跨行原始串里的 shell 被当块注释抹了：{prod:?}"
    );
    assert!(
        prod.contains("keep_me()"),
        "原始串把后面的真代码吃了：{prod:?}"
    );
}

/// 抹成**等长空格** ⇒ 行数与字节数都不变 ⇒ [`pin_line`] 的行号、
/// [`find_pinned`] 的字节偏移一格都不漂。
#[test]
fn stripping_block_comments_moves_neither_a_line_nor_a_byte() {
    let src = "fn a() {\n    /* 多字节也要\n       等长抹掉 */\n    keep_me();\n}\n";
    let out = strip_block_comments(src);
    assert_eq!(
        out.len(),
        src.len(),
        "字节数变了 ⇒ `find_pinned` 的偏移全体漂"
    );
    assert_eq!(
        out.split('\n').count(),
        src.split('\n').count(),
        "行数变了 ⇒ `pin_line` 的行号全体错位"
    );
    assert!(!out.contains("等长抹掉"), "没剥干净：{out:?}");
}

/// 🔴 兜底：模型崩了就**一个字都不剥**（宁可留洞，不许造假红），
/// 而且这件事**说得出来**（`block_comment_model_holds` 为 `false`）。
#[test]
fn a_broken_model_strips_nothing_and_says_so() {
    let unterminated = "fn a() {\n    /* 开了不收口\n    keep_me();\n}\n";
    assert!(
        !block_comment_model_holds(unterminated),
        "没收口的块注释居然被判成模型站得住"
    );
    assert_eq!(
        strip_block_comments(unterminated),
        unterminated,
        "兜底没有原样返回 —— 那会把真代码剥掉、造一片假红"
    );
}

/// 本 crate 自己的源码上，块注释词法**不许走兜底**（吃自己的狗粮）。
/// 树级的那两份（monitor / backend）由两侧各自的判据钉着。
/// ⚠ 两个单位一起量：整份文件 ＋ 按 `#[test]` 切出的每一块。
#[test]
fn this_crate_never_falls_back_to_not_stripping() {
    // 🔴 **语料根要跨两棵树。**
    //
    // 本条的块那一半数的是「按 `#[test]` 切出来的块」，而本 crate 的测试模块
    // 剖分之后整个住进了 `<repo>/tests/common/guard-core/`。
    // 上一版只给 `<crate>/src` 一棵根 ⇒ 块数从 30+ 掉到 1，本条**当场红**
    // （红得对：它的自检逐字说「切法坏了，本条的块那一半此刻是空转的」）。
    // ⇒ 按 `§6.3` B 类的修法补上测试那一棵，**地板一格没往下拧**（仍是 30）。
    // ⚠ `min_files` 从 1 拧到 **2**：那是**往上**拧 —— 两棵根都必须真的读到东西，
    //   少读一棵就红。给 1 的话「测试树没读到」会零命中地绿。
    let crate_src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    // `<crate>` = `<repo>/src/common/guard-core` ⇒ 上去三级是仓根。
    let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .ancestors()
        .nth(3)
        .expect("从 crate 目录上去三级该是仓根")
        .to_path_buf();
    let crate_tests = repo.join("tests/common/guard-core");
    assert!(
        crate_tests.is_dir(),
        "{crate_tests:?} 不在 —— 本 crate 的测试树住址变了，\
         别把下面那棵根删掉了事（删掉就回到「块那一半空转」那个状态）"
    );
    // 两棵根互不包含（`§5.4b` 纪律 1）：一棵在 `src/` 下、一棵在 `tests/` 下。
    // 块数地板 250：登记表（`rules/` 里一百五十来块）住这棵测试树。
    assert_block_comment_model_holds(&[&crate_src, &crate_tests], 2, 250);
}

/// 🔴🔴 **钉「剥法的输入单位 = 看门判据的输入单位」这条关系。**
///
/// # 它钉的**不是**一个形状
///
/// 不是「剥法必须按文件跑」这句话（那是一个形状，换个写法就绕过去了），
/// 而是**「先切块再剥」与「先剥再切块」这两条路答案不同**这件事本身。
/// 只要它们不同，「剥法在哪个单位上跑」就是一个**承重**的选择，
/// 而看门判据 [`assert_block_comment_model_holds`] 量的单位就必须把它包住。
///
/// # 活体夹具（**不是空真**：它今天真的分得开两条路）
///
/// `/*` 落在 A 块里、`*/` 落在 B 块里 —— **整份文件配平、单块不配平**。
/// 对 rustc 这就是一条普通的跨行块注释（编得过），所以
/// **看门判据的文件那一半在它上面是绿的**，而块那一半会红。
/// 这一形在真仓上实打过：两条整份文件的判据全绿。
///
/// ⚠ **谁退掉哪一格会让本条红**：兜底改成「照剥」⇒ ② 断；
/// 词法不再跨行延续状态 ⇒ ① 或 ④ 断；剥法不再抹掉注释内容 ⇒ ③ 断；
/// 「剥完再切」不再收掉注释里那条边界 ⇒ ⑤ 断。
#[test]
fn cutting_first_and_stripping_first_do_not_give_the_same_answer() {
    // 自指：这两个串**运行时拼** —— 写死会让本文件自己多出一条边界 / 被判据数到。
    let attr = concat!("#[te", "st]");
    let gate = concat!("demand_tmux_", "shim(");
    // A 块开了块注释而没收口；收口的 `*/` 落在 B 块里。
    let straddling = format!(
        "{attr}\nfn a() {{\n    /*\n    let shim = {gate}\"x\");\n}}\n\n\
             {attr}\nfn b() {{\n    */\n    let _ = 0;\n}}\n"
    );
    // ① 整份文件那一档**是配平的** ⇒ 看门判据的文件那一半在它上面绿。
    assert!(
        block_comment_model_holds(&straddling),
        "夹具坏了：整份文件本该配平（一个 `/*` 一个 `*/`），否则下面证不出「文件级看不见」"
    );
    // ② 先切块再剥 ⇒ 单位是**块**，而块上模型崩了（兜底）。
    let cut_first = test_attr_chunks(&straddling);
    let broken: Vec<usize> = cut_first
        .iter()
        .enumerate()
        .filter(|(_, c)| !block_comment_model_holds(c))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(
        broken.len(),
        1,
        "先切块再剥：本该恰好 1 块掉进兜底（整份配平、单块不配平），实得 {broken:?}；\
             切出 {} 块。**这一格断了就说明两条路不再分得开** —— 那时本条钉的关系没了对象，\
             回来重新造夹具，别把本条删掉。",
        cut_first.len()
    );
    // ③ 兜底 = 一个字都不剥 ⇒ 注释里那句真调用**原样活着**，洞是开着的。
    assert!(
        strip_comment_lines(&cut_first[broken[0]]).contains(gate),
        "兜底那一块居然被剥了 —— 那么「宁可留洞，不许造假红」这条取舍变了，\
             本条的 ② 与它一起要重判"
    );
    // ④ 先剥整份再切块 ⇒ 每一块都干净，注释里那句话**一块都不剩**。
    let stripped_first = strip_comment_lines(&straddling);
    let after = test_attr_chunks(&stripped_first);
    for (i, c) in after.iter().enumerate() {
        assert!(
            block_comment_model_holds(c),
            "先剥再切之后第 {i} 块仍然掉进兜底 —— 剥法没把跨块的那条注释吃掉"
        );
        assert!(
            !c.contains(gate),
            "先剥再切之后第 {i} 块里还留着注释里那句真调用 —— 洞没关上：{c:?}"
        );
    }
    // ⑤ 前置问题的答案：**落在块注释里面的那条 `#[test]`
    //    边界会被剥掉**，于是前后两块合成一块。那是**对的** —— 注释里的 `#[test]`
    //    不是一条测试。而行数一个都不少（剥法等长抹空格 / 整行换空行）。
    assert_eq!(
        (cut_first.len(), after.len()),
        (2, 1),
        "边界数变了：剥之前该切出 2 块（第二条 `{attr}` 落在块注释里面）、\
             剥之后该只剩 1 块。这一格是「剥完再切，边界本身会不会被剥掉」那个前置问题的读数"
    );
    assert_eq!(
        stripped_first.lines().count(),
        straddling.lines().count(),
        "行数变了 ⇒ `pin_line` 的行号与 `.lines().take(n)` 的窗口全体错位"
    );
    // ⑥ 对照臂（**块内配平**那一形）：先切块再剥**照样剥得掉**
    //    ⇒ 块注释词法还在，本条治的是**作用域**不是词法。
    let contained = format!(
        "{attr}\nfn a() {{\n    /*\n    let shim = {gate}\"x\");\n    */\n    let _ = 0;\n}}\n\n\
             {attr}\nfn b() {{\n    let _ = 1;\n}}\n"
    );
    for (i, c) in test_attr_chunks(&contained).iter().enumerate() {
        assert!(
            block_comment_model_holds(c),
            "对照臂第 {i} 块本该配平（`/*` 与 `*/` 都在块内），夹具坏了"
        );
        assert!(
            !strip_comment_lines(c).contains(gate),
            "对照臂第 {i} 块：块内配平的块注释没被剥掉 —— **块注释词法丢了**"
        );
    }
}

/// 行数不许变 —— [`pin_line`] 报的是行号，剥法改变行数就等于让它的读数全体漂一格。
#[test]
fn stripping_trailing_comments_keeps_the_line_count() {
    let src = "fn a() { let _ = 0; } // 尾\nfn b() {}\nlet u = \"a//b\";\n";
    assert_eq!(
        strip_trailing_comments(src).split('\n').count(),
        src.split('\n').count(),
        "行数变了 ⇒ pin_line 的行号全体错位"
    );
}

/// `assert_no_test_code` 真的会咬人（否则它是安慰剂）。
#[test]
fn the_leak_check_actually_bites() {
    let attr = format!("#[{}]", "test");
    let leaked = format!("{attr}\nfn t() {{}}\n");
    let r = std::panic::catch_unwind(|| assert_no_test_code("自检", &leaked));
    assert!(r.is_err(), "喂进带测试属性的文本却没红 —— 判据形同虚设");
    // 反向：干净文本不许误报
    assert_no_test_code("自检", "fn a() {}\n");
}

/// 本 crate 自己的源码也要剥得干净（吃自己的狗粮）。
#[test]
fn this_crate_strips_clean() {
    assert_tree_strips_clean(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        1,
    );
}

/// 一份「生产 ＋ 一个测试模块 ＋ 生产」的语料，可见性修饰由调用方给。
///
/// 三段都带**只在自己那一段出现**的锚点 ⇒ 剥对了、剥过头了、没剥都分得开。
fn vis_fixture(vis: &str) -> String {
    format!(
        "fn head_anchor() {{}}\n\
             #[cfg(test)]\n\
             {vis}mod t {{\n    \
                 fn inside_anchor() {{}}\n    \
                 #[{}]\n    \
                 fn x() {{}}\n\
             }}\n\
             fn tail_anchor() {{}}\n",
        "test"
    )
}

/// 🔴 剥法认得出**带任何可见性修饰**的测试模块 —— 认的是形状，不是前缀表。
///
/// # 这条判据凭什么杀得死「换成一张前缀表」那条退路
///
/// 表里前五档（无修饰 · `pub` · `pub(crate)` · `pub(super)` · `pub(self)`）任何一张
/// 前缀表都列得出来。承重的是后面那一档：`pub(in crate::…)` 的**路径任意长**，
/// 而这里逐档拉到 8 层 —— 前缀表要接住它就得写成无穷张表。
/// 再加两档**空白形状**（`pub  (crate)` / `pub(crate)   mod`）：Rust 允许，
/// 而按整段字面比对的写法接不住。
///
/// **死值验**：把 `test_module_ranges` 里那一句退回 `mod_line.starts_with("mod ")`
/// ⇒ 本条必须红。
#[test]
fn a_test_module_is_recognised_whatever_its_visibility() {
    let mut vis: Vec<String> = ["", "pub ", "pub(crate) ", "pub(super) ", "pub(self) "]
        .iter()
        .map(|s| (*s).to_string())
        .collect();
    for depth in 1..=8 {
        let path = (0..depth)
            .map(|k| format!("m{k}"))
            .collect::<Vec<_>>()
            .join("::");
        vis.push(format!("pub(in crate::{path}) "));
    }
    // 空白也是形状的一部分（`pub (crate) mod` / `pub(crate)   mod` 都是合法 Rust）。
    vis.push("pub  (crate) ".to_string());
    vis.push("pub(crate)   ".to_string());
    assert!(vis.len() >= 15, "语料退化了：只剩 {} 档", vis.len());

    for v in &vis {
        let src = vis_fixture(v);
        let prod = production_source(&src);
        let test = test_source(&src);
        assert!(
            !prod.contains("inside_anchor"),
            "可见性写成 {v:?} 时测试模块没被剥掉 —— 整段测试代码留在生产段里。\n生产段：{prod:?}"
        );
        for keep in ["head_anchor", "tail_anchor"] {
            assert!(
                prod.contains(keep),
                "可见性写成 {v:?} 时把 {keep} 也剥掉了（剥过头）：{prod:?}"
            );
        }
        assert!(
            test.contains("inside_anchor"),
            "可见性写成 {v:?} 时测试段里没有模块体：{test:?}"
        );
        assert_eq!(
            prod.len() + test.len(),
            src.len(),
            "可见性写成 {v:?} 时两半拼不回原文"
        );
    }
}

/// [`strip_visibility`] 的**反向那半**：不是可见性修饰的东西一个字都不许切。
///
/// 少了这一条，把它写成 `line.trim_start_matches(|c| c != 'm')` 之类的粗刀也能过上一条。
#[test]
fn strip_visibility_leaves_everything_else_alone() {
    for line in [
        "mod tests {",
        "pubsub_mod tests {", // `pub` 只是标识符的开头
        "publish mod x {",    // 同上
        "pub(crate mod x {",  // 括号不配平 ⇒ 不认，原样退回
        "fn pub_thing() {",
        "use super::*;",
        "",
    ] {
        assert_eq!(
            strip_visibility(line),
            line,
            "{line:?} 里没有可见性修饰，却被切了"
        );
    }
    assert_eq!(strip_visibility("pub mod x {"), "mod x {");
    assert_eq!(strip_visibility("pub(crate) mod x {"), "mod x {");
    assert_eq!(strip_visibility("pub(in crate::a::b) mod x {"), "mod x {");
}

/// 🔴 **「剥法认不出的测试模块」这一族有人在数** —— 而且它数得出下一形。
///
/// 三组语料，每组都是剥法今天**认不出**的写法（属性与 `mod` 之间夹了东西 / 同一行 /
/// 属性写成 `cfg(all(test, …))` 且夹了别的属性）⇒ [`assert_no_unstripped_test_module`]
/// 必须逐个咬住，**并把 `who` 印进去**（点名那份文件是这条判据的产出，不是附赠）。
///
/// ⚠ 反向那半同样承重：`#[cfg(test)]` 挂在**不是 `mod`** 的花括号体上（`fn`/`impl`/`enum`/
/// `thread_local!`）是本仓真盘上 31 处的现状，**不许红**；无花括号体的 `mod x;` 也不许红。
#[test]
fn the_unstripped_test_module_alarm_names_the_file() {
    let cfg = format!("#[{}({})]", "cfg", "test");
    // 这三条都是「剥法认不出」的形状：`production_source` 剥不掉它们。
    let unseen = [
        // 属性与 `mod` 之间夹了一行文档注释
        format!("fn a() {{}}\n{cfg}\n/// 说明\nmod later {{\n    fn z() {{}}\n}}\n"),
        // 同一行
        format!("fn a() {{}}\n{cfg} mod inline {{\n    fn z() {{}}\n}}\n"),
        // 复合 cfg ＋ 夹了另一条属性
        format!(
            "fn a() {{}}\n#[{}(all({}, unix))]\n#[allow(dead_code)]\nmod both {{\n    fn z() {{}}\n}}\n",
            "cfg", "test"
        ),
    ];
    for (k, src) in unseen.iter().enumerate() {
        let prod = production_source(src);
        assert!(
            prod.contains("fn z()"),
            "第 {k} 组语料本该是「剥法认不出」的，可它被剥掉了 —— 语料失效，本条在空转"
        );
        let r = std::panic::catch_unwind(|| {
            assert_no_unstripped_test_module("某棵树/某文件.rs", &prod)
        });
        let e = r.expect_err(&format!("第 {k} 组语料没红 —— 这就是那个不会响的闹钟"));
        let msg = e.downcast_ref::<String>().cloned().unwrap_or_else(|| {
            e.downcast_ref::<&str>()
                .map(|s| (*s).to_string())
                .unwrap_or_default()
        });
        assert!(
            msg.contains("某棵树/某文件.rs"),
            "第 {k} 组红了但没点名那份文件：{msg}"
        );
    }
    // 反向：这些**不许**红。
    let quiet = [
        format!("{cfg}\nmod decl_only;\nfn a() {{}}\n"),
        format!("{cfg}\nfn helper() {{}}\n"),
        format!("{cfg}\nimpl Drop for G {{\n    fn drop(&mut self) {{}}\n}}\n"),
        format!("{cfg}\nenum V {{\n    A,\n}}\n"),
        format!("{cfg}\nthread_local! {{\n    static X: u8 = 0;\n}}\n"),
        format!("{cfg}\npub(crate) use m::x;\n"),
        "fn a() {}\nlet s = \"model_id\";\n".to_string(),
    ];
    for (k, src) in quiet.iter().enumerate() {
        assert_no_unstripped_test_module("不该红", src);
        let _ = k;
    }
}

/// `assert_no_unstripped_test_module` 与剥法**不共用匹配单位** —— 这是它不会一起瞎掉的理由。
///
/// 用 `modern_thing` / `commodity` 这种**含 `mod` 子串但不是 `mod` 这个词**的行钉住：
/// 若哪天有人把它退回裸 `contains("mod")`，本条当场红。
#[test]
fn the_alarm_matches_mod_as_a_word_not_as_a_substring() {
    let cfg = format!("#[{}({})]", "cfg", "test");
    for line in [
        "fn modern_thing() {",
        "impl Commodity for X {",
        "struct Model {",
    ] {
        assert_no_unstripped_test_module("不该红", &format!("{cfg}\n{line}\n}}\n"));
    }
    // 而真的 `mod` 这个词必须咬住。
    let r = std::panic::catch_unwind(|| {
        assert_no_unstripped_test_module("该红", &format!("{cfg}\npub(crate) mod m {{\n}}\n"))
    });
    assert!(r.is_err(), "真的 `mod` 没咬住 —— 匹配单位缩得太小了");
}

/// ★ `production_source` 与 `test_source` 必须是**互补的两半**。
///
/// 它们共用 `test_module_ranges`，这条钉的是「共用」这件事真的成立：
/// 两半拼起来的长度等于原文（区间不重叠、不漏），且各自只装该装的东西。
#[test]
fn production_and_test_halves_partition_the_source() {
    let src = "fn a() {}\n#[cfg(test)]\nmod m1 {\n    fn t1() {}\n}\nfn b() {}\n\
                   #[cfg(test)]\nmod m2 {\n    fn t2() {}\n}\nfn c() {}\n";
    let prod = production_source(src);
    let test = test_source(src);
    assert_eq!(
        prod.len() + test.len(),
        src.len(),
        "两半拼不回原文 —— 区间重叠或漏了：\nprod={prod:?}\ntest={test:?}"
    );
    for t in ["fn t1()", "fn t2()"] {
        assert!(test.contains(t), "{t} 不在测试段里：{test:?}");
        assert!(!prod.contains(t), "{t} 漏进了生产段：{prod:?}");
    }
    for pcode in ["fn a()", "fn b()", "fn c()"] {
        assert!(prod.contains(pcode), "{pcode} 不在生产段里：{prod:?}");
        assert!(!test.contains(pcode), "{pcode} 漏进了测试段：{test:?}");
    }
}

// ── F24：匹配单位比事实小 ────────────────────────────────────────────
//
// 下面每一条都配一句**对照**：先证明裸 `contains` 在同一份输入上是绿的，
// 再证明 `find_pinned` / `pin_line` 是红的。没有对照那半，就分不清
// 「判据抓到了」和「输入本来就不含那个串」。

/// `contains_word` 不要求唯一，但仍然要求有边界。
#[test]
fn contains_word_needs_a_boundary_but_not_uniqueness() {
    assert!(
        contains_word("let ccm = x; ccm.len(); ccm", "ccm"),
        "多次出现不该拒绝"
    );
    assert!(
        !contains_word("let ccm_raw = 1;", "ccm"),
        "`ccm_raw` 不是 `ccm` 这个词"
    );
    assert!(
        "let ccm_raw = 1;".contains("ccm"),
        "对照组前提不成立：裸 contains 在这里是绿的"
    );
    assert!(!contains_word("anything", ""), "空 needle 一律否");
}

/// ★ F05 的形状：中文短语被撑大（`起流` ⊂ `起流程`）。
#[test]
fn a_cjk_needle_that_got_stretched_is_rejected() {
    let hay = "[perf] 起流程 耗时 12ms";
    assert!(
        hay.contains("起流"),
        "对照组前提不成立：输入里本来就没有那个子串"
    );
    let e = find_pinned(hay, "起流").expect_err("被撑大的命中必须红");
    assert!(e.contains("被撑大"), "诊断没点明是被撑大：{e}");
    // 反向：真的是 `起流` 时不许红。
    assert!(find_pinned("[perf] 起流 耗时", "起流").is_ok());
}

/// ★ F16 的形状：连字符续接（`src/backend` ⊂ `src/backend-X`）。
#[test]
fn a_hyphen_extension_is_rejected() {
    let hay = "working-directory: src/backend-X\n";
    assert!(hay.contains("src/backend"), "对照组前提不成立");
    assert!(find_pinned(hay, "src/backend").is_err());
    assert!(find_pinned("working-directory: src/backend\n", "src/backend").is_ok());
}

/// ★ `polling_registry` 的活样本：`sleep 1` ⊂ `sleep 10`。
///
/// 判据名与头注都写着「**每秒**」，而 `sleep 10` 让裸 `contains` 照样绿 ——
/// 事实（每秒）变了，判据不知道。
#[test]
fn sleep_one_does_not_match_sleep_ten() {
    let ten = "    while :; do\n      sleep 10\n    done\n";
    assert!(
        ten.contains("sleep 1"),
        "对照组前提不成立：裸 contains 在这里本该是绿的"
    );
    assert!(
        find_pinned(ten, "sleep 1").is_err(),
        "`sleep 10` 被当成了 `sleep 1`"
    );
    let one = "    while :; do\n      sleep 1\n    done\n";
    assert!(find_pinned(one, "sleep 1").is_ok(), "真的是每秒时不许红");
}

/// ★ F19 的形状：needle 不唯一 ⇒ 断言指不明是哪一处。
#[test]
fn a_needle_that_matches_two_places_is_rejected() {
    let hay = "fn a(exe_suffix: &str) {}\nfn b(exe_suffix: &str) {}\n";
    assert!(hay.contains("exe_suffix: &str"), "对照组前提不成立");
    let e = find_pinned(hay, "exe_suffix: &str").expect_err("两处命中必须红");
    assert!(e.contains("命中 2 处"), "诊断没说清有几处：{e}");
}

/// 空 needle 会匹配到任何地方 ⇒ 拒绝，不许静默 `Ok`。
#[test]
fn an_empty_needle_is_rejected() {
    assert!(find_pinned("whatever", "").is_err());
}

/// 一处都没有时的诊断要说「空转」，不能只说「不匹配」——
/// 抽取面画错和事实真没了是两回事，诊断得让人分得出来。
#[test]
fn a_missing_needle_says_the_guard_is_idling() {
    let e = find_pinned("nothing here", "absent_token").expect_err("找不到必须红");
    assert!(e.contains("空转"), "诊断没提醒可能是抽取面画错了：{e}");
}

/// ★ `pin_line`：`find_pinned` 的边界判据挡不住「同一行被加长」中分隔符非标识符的那类。
#[test]
fn pin_line_catches_what_the_boundary_check_cannot() {
    let hay = "defaults:\n  working-directory: src/backend/sub\n";
    // `/` 不是标识符字符 ⇒ 边界看起来是干净的，`find_pinned` 会放过。
    assert!(
        find_pinned(hay, "working-directory: src/backend").is_ok(),
        "本条的前提是 find_pinned 在这里放过 —— 前提变了就把这条一起改"
    );
    let e = pin_line(hay, "working-directory: src/backend").expect_err("整行判据必须红");
    assert!(e.contains("撑大"), "诊断没点明事实被撑大：{e}");
    assert!(
        pin_line(
            "  working-directory: src/backend\n",
            "working-directory: src/backend"
        )
        .is_ok(),
        "trim 之后相等的行不许红"
    );
}

/// `pin_line` 的两行同名情形。
#[test]
fn pin_line_rejects_two_identical_lines() {
    let e = pin_line("a\nx\nb\nx\n", "x").expect_err("两行相同必须红");
    assert!(e.contains("有 2 行"), "诊断没说有几行：{e}");
}

// ── 夹具：区间在「不是代码」的字节上收尾 ──────────────────────
//
// 三形共一个病：收尾针「列 0 的右大括号」原先在**裸文本**上找。
// 三份夹具各自只装一形，撤掉修法（锚点改回裸 `src`）时**三条一起红**。

/// 一份「生产 ＋ 一个测试模块（里面藏着一个列 0 `}` 的 `x`）＋ 生产」的语料。
///
/// `head` / `tail` 两个锚点**只在自己那一段出现** ⇒ 剥对了、剥早了、剥过头了三种都分得开。
fn early_close_fixture(inner: &str) -> String {
    let cfg = format!("#[{}(test)]", "cfg");
    format!(
        "fn prod_head_anchor() {{}}\n\
             {cfg}\n\
             mod t {{\n    \
                 fn probe() {{\n\
             {inner}    \
                 }}\n    \
                 fn tail_anchor_only_in_tests() {{}}\n\
             }}\n\
             fn prod_tail_anchor() {{}}\n"
    )
}

/// 三形各判一次：区间**不许**在字符串/注释里的列 0 `}` 上收尾。
#[test]
fn a_column_zero_brace_that_is_not_code_does_not_close_the_test_module() {
    let shapes: [(&str, &str); 3] = [
        (
            "原始字符串",
            concat!(
                "        let s = r#\"\n",
                "fn inner() {\n",
                "}\"#;\n",
                "        let _ = s;\n",
            ),
        ),
        (
            "块注释",
            concat!(
                "        /*\n",
                "}\n",
                "        */\n",
                "        let _ = 0;\n",
            ),
        ),
        (
            "普通串里的真换行",
            concat!("        let s = \"\n", "}\";\n", "        let _ = s;\n"),
        ),
    ];
    for (what, inner) in shapes {
        let src = early_close_fixture(inner);
        let prod = production_source(&src);
        let test = test_source(&src);
        assert!(
            test.contains("tail_anchor_only_in_tests"),
            "[{what}] 测试段少了尾巴 —— 区间在字符串/注释里提前收尾了：\n{test}"
        );
        assert!(
            !prod.contains("tail_anchor_only_in_tests"),
            "[{what}] 测试代码漏进生产段 —— 每一条按生产段扫的判据在这份文件上人群都错了：\n{prod}"
        );
        for keep in ["fn prod_head_anchor()", "fn prod_tail_anchor()"] {
            assert!(
                prod.contains(keep),
                "[{what}] 剥过头了，生产段少了 `{keep}`：\n{prod}"
            );
        }
        assert_eq!(
            prod.len() + test.len(),
            src.len(),
            "[{what}] 两半拼不回原文 —— 区间重叠或漏了"
        );
    }
}

/// 掩码只抹「不是代码」的字节，**等长**，而且真的把那几档都抹掉了。
#[test]
fn the_lexical_mask_blanks_only_non_code_bytes_and_keeps_the_length() {
    let src = concat!(
        "let a = \"str{\";\n",
        "let b = '{';\n",
        "let c = r#\"raw{\"#;\n",
        "// line{\n",
        "/* block{ */\n",
        "let d = 1; // 尾{\n",
        "fn f() {}\n",
    );
    let m = mask_all_literals(src).expect("这份文本词法收得了口");
    assert_eq!(m.len(), src.len(), "掩码不等长 ⇒ 所有字节偏移全体错位");
    assert_eq!(
        m.matches('{').count(),
        1,
        "只该剩下 `fn f() {{}}` 那一个 `{{`，实得：\n{m}"
    );
    assert!(m.contains("let a = "), "把代码也抹掉了：\n{m}");
    assert!(m.contains("fn f() {}"), "把代码也抹掉了：\n{m}");
    // 兜底那一档：收不了口的原始串 ⇒ `None`，而不是乱抹一气。
    assert!(
        mask_all_literals("let x = r#\"never closed\n").is_none(),
        "词法收不了口却没走兜底"
    );
}

/// `code_only` 只留代码：串里 · 注释里写到的名字不在，同一个名字写成代码照在；词法收不了口 ⇒ 原样。
#[test]
fn code_only_keeps_code_and_blanks_literals_and_comments() {
    let lit =
        code_only("let s = \"Needle::new(x)\";\n// Needle::new(y)\n/* Needle */\nlet c = 'N';\n");
    assert!(!lit.contains("Needle"), "字面量 · 注释没遮掉：\n{lit}");
    assert!(!lit.contains('N'), "字符字面量没遮掉：\n{lit}");
    let code = code_only("for e in Needle::new(x) {}\n");
    assert!(code.contains("Needle::new(x)"), "把代码也遮掉了：\n{code}");
    let broken = "let x = r#\"never closed Needle\n";
    assert_eq!(code_only(broken), broken, "收不了口时没原样回来");
}

/// 按语言认的那一形：TS 的单引号串 · 模板串（连 `${}`）· 正则字面量 · 注释抹成空格，引号与正则的两道 `/` 留着；
/// 一个字符换一个空格（逐字符等长，按列回原文取字面量靠这一点）。同一段按 Rust 认：`'x//y'` 不是串，`//` 起是注释。
#[test]
fn code_only_quoted_reads_ts_literals_and_keeps_quotes() {
    let src = concat!(
        "const a = 'x//y'; // 注释\n",
        "const b = `t ${c}`; const r = /\"/; /* 块 */ f(\"中\");\n",
        "x = y / 2; z = w / 3;\n",
    );
    let ts = code_only_quoted(src, Lang::Ts);
    assert_eq!(
        ts,
        concat!(
            "const a = '    ';      \n",
            "const b = `      `; const r = / /;         f(\" \");\n",
            "x = y / 2; z = w / 3;\n",
        ),
        "TS 那一形认错了"
    );
    assert_eq!(ts.chars().count(), src.chars().count(), "不是逐字符等长");
    let rs = code_only_quoted(src, Lang::Rust);
    assert_eq!(
        rs.lines().next(),
        Some(format!("const a = 'x{}", " ".repeat(11)).as_str()),
        "Rust 那一形把单引号当了串：\n{rs}"
    );
    // 收不了口照样抹到文件尾（不回原样）。
    assert_eq!(code_only_quoted("a('b\n", Lang::Ts), "a(' \n");
}

/// 只抹注释、串原样留着（引用常写在串里）；正则字面量的内容照样抹掉。
#[test]
fn code_and_strings_blanks_comments_only() {
    let src = "f('a//b'); // 注释\nconst r = /x\"/; /* c */ g(`t`);\n";
    assert_eq!(
        code_and_strings(src, Lang::Ts),
        "f('a//b');      \nconst r = /  /;         g(`t`);\n"
    );
    assert_eq!(
        code_and_strings("let s = \"a//b\"; // c\n", Lang::Rust),
        "let s = \"a//b\";     \n"
    );
}

// ── 区间收尾的自检 ──
/// 新判据**真的会咬人**：切出来的区间花括号不配平就红，配平就不红。
#[test]
fn the_brace_balance_check_actually_bites() {
    let cfg = format!("#[{}(test)]", "cfg");
    // 收不了尾（文件到头都没有列 0 的 `}`）⇒ 区间一路吞到 EOF ⇒ `{` 比 `}` 多。
    let unbalanced = format!("fn a() {{}}\n{cfg}\nmod t {{\n    fn x() {{}}\n");
    let r = std::panic::catch_unwind(|| {
        assert_test_module_ranges_are_brace_balanced("该红", &unbalanced)
    });
    assert!(r.is_err(), "不配平的区间没咬住 —— 本条是安慰剂");
    // 反向：正常语料不许误报，而且它**真的看过区间**（不是零命中地绿）。
    let ok = format!("fn a() {{}}\n{cfg}\nmod t {{\n    fn x() {{}}\n}}\nfn b() {{}}\n");
    assert_eq!(
        test_module_ranges(&ok).len(),
        1,
        "夹具本身没切出区间 ⇒ 下面那句「不许红」是空真"
    );
    assert_test_module_ranges_are_brace_balanced("不许红", &ok);
}

/// 词法收不了口时，新判据说的是「**判不了**」，不是静默通过。
#[test]
fn the_brace_balance_check_says_it_cannot_tell_when_the_lexer_gives_up() {
    let src = "fn a() {}\nlet x = r#\"never closed\n";
    let e =
        std::panic::catch_unwind(|| assert_test_module_ranges_are_brace_balanced("判不了", src))
            .expect_err("词法兜底时必须出声");
    let msg = e
        .downcast_ref::<String>()
        .map(String::as_str)
        .unwrap_or_default();
    assert!(msg.contains("判不了"), "诊断没说「判不了」：{msg}");
}
// ── /区间收尾的自检 ──

/// `assert_tree_strips_clean` 的计数自检真的会咬人。
#[test]
fn the_tree_walk_floor_actually_bites() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let r = std::panic::catch_unwind(|| assert_tree_strips_clean(&root, 9_999));
    assert!(r.is_err(), "地板远高于实际文件数却没红 —— 计数自检是空转的");
}

// ── P28D1-selftest：`assert_stripper_keeps` 的行为自检 ──

/// 一份**照 `stream_source/` 形状**造的夹具：第一个测试模块在中段，
/// 真正要扫的生产代码在它**后面**。锚点表里的针必须住在后半段。
fn p28_fixture() -> &'static str {
    "fn early() {}\n\
     #[cfg(test)]\n\
     mod early_tests {\n\
     \x20   #[test]\n\
     \x20   fn t() {}\n\
     }\n\
     fn parse_frame() {}\n\
     async fn stream_loop() {}\n"
}

/// ★ 正题：针住在第一个测试模块之后 ⇒ 三件都成立 ⇒ 不许红。
#[test]
fn the_stripper_control_passes_when_the_anchor_lives_after_the_first_test_module() {
    assert_stripper_keeps(
        "夹具",
        p28_fixture(),
        &["fn parse_frame", "async fn stream_loop"],
    );
}

/// ★ 过剥那一半：针压根不在生产段里 ⇒ 必须红，且红在「剥过头」上。
#[test]
fn the_stripper_control_reds_when_the_anchor_is_gone() {
    let r = std::panic::catch_unwind(|| {
        assert_stripper_keeps("夹具", p28_fixture(), &["fn nowhere_to_be_found"])
    })
    .expect_err("针不在生产段里却没红 —— 过剥那一半是空转的");
    let msg = r
        .downcast_ref::<String>()
        .map(String::as_str)
        .unwrap_or_default();
    assert!(msg.contains("剥过头"), "诊断没说「剥过头」：{msg}");
}

/// 🔴 **最要紧的一格**：针住在第一个测试模块**之前** ⇒ 便宜近似也留得住它
/// ⇒ 这条对照不再有判别力 ⇒ 必须红，而**不是**静默当成通过。
///
/// 没有这一格，[`assert_stripper_keeps`] 就会退化成一句普通的存在性断言：
/// 谁把守卫的剥法换回便宜近似，它照样绿。
#[test]
fn the_stripper_control_reds_when_the_anchor_cannot_tell_the_two_strippers_apart() {
    let r = std::panic::catch_unwind(|| {
        // `fn early` 在第一个测试模块之前 —— 便宜近似留得住它。
        assert_stripper_keeps("夹具", p28_fixture(), &["fn early"])
    })
    .expect_err("针在第一个测试模块之前却没红 —— 这条对照可以被填成恒真的");
    let msg = r
        .downcast_ref::<String>()
        .map(String::as_str)
        .unwrap_or_default();
    assert!(msg.contains("对照失去意义"), "诊断没说这一格的性质：{msg}");
}

/// 空锚点表是**恒真**，比没有这条对照更坏（它看起来像覆盖）⇒ 必须红。
#[test]
fn an_empty_anchor_list_is_rejected_rather_than_silently_passing() {
    let r = std::panic::catch_unwind(|| assert_stripper_keeps("夹具", p28_fixture(), &[]));
    assert!(r.is_err(), "空锚点表被放过了 —— 那是一条恒真的判据");
}

/// 夹具自检：上面四条全靠「第一个测试模块之后真的还有生产代码」这个前提。
/// 夹具形状漂了的话，那几条会**一起**变成空真 —— 所以这个前提自己也要有判据。
#[test]
fn the_p28_fixture_really_has_production_code_after_its_first_test_module() {
    let src = p28_fixture();
    let cheap = src.split("\n#[cfg(test)]").next().unwrap_or(src);
    assert!(
        cheap.contains("fn early"),
        "夹具的第一个测试模块前面没有生产代码了：{cheap:?}"
    );
    assert!(
        !cheap.contains("fn parse_frame"),
        "夹具的第一个测试模块**后面**没有生产代码了 ⇒ 上面那几条对照全部空真：{cheap:?}"
    );
}
// ── /P28D1-selftest ──

/// `*` 打头的真代码行（解引用赋值）剥完还在：词法收得了口 ⇒ 块注释已由词法抹掉，行前缀那一层一行都不再按 `*` 删；
/// 已经过了 [`production_code`] 的文本再剥一次也一样（两层剥法叠着用，结果不变）。
#[test]
fn a_line_that_starts_with_a_deref_survives_comment_stripping() {
    let src = "fn f(out: &mut i32, rc: &mut u32) {\n    /* 块\n     * 续行\n     */\n    *out = 5;\n    *rc = 7;\n}\n";
    assert!(block_comment_model_holds(src), "夹具坏了：本该配平");
    for (how, s) in [
        ("剥一次", strip_comment_lines(src)),
        ("过了生产段再剥", strip_comment_lines(&production_code(src))),
    ] {
        assert!(
            s.contains("*out = 5;") && s.contains("*rc = 7;"),
            "{how}：`*` 打头的真代码行被当成块注释续行抹掉了 ⇒ 扫它的判据零命中照样绿：{s:?}"
        );
        assert!(!s.contains("续行"), "{how}：块注释的续行没剥掉：{s:?}");
        assert_eq!(s.lines().count(), src.lines().count(), "{how}：行数变了");
    }
}

/// 兜底那一形（词法收不了口：一个没收尾的串）：`*` 续行只在 `/*` 开了、还没 `*/` 的那一截里认；
/// 块外 `*` 打头的真代码照留，块里不以 `*` 打头的那几行照旧不剥（宁可留洞，不许造假红）。
#[test]
fn in_the_fallback_a_star_line_is_a_continuation_only_inside_a_block() {
    let src = "let s = \"没收尾;\n*out = 1;\n/* 开\n * 续行\n */\nx();\n";
    assert!(!block_comment_model_holds(src), "夹具坏了：本该走兜底");
    let s = strip_comment_lines(src);
    assert!(
        s.contains("*out = 1;"),
        "块外 `*` 打头的真代码被剥了：{s:?}"
    );
    assert!(!s.contains("续行"), "块里的 `*` 续行没剥：{s:?}");
    assert!(s.contains("x();"), "块收口之后的代码被剥了：{s:?}");
    assert_eq!(s.lines().count(), src.lines().count(), "行数变了");
}

/// 同一进程里同一棵仓里的根、同一组后缀再走一次不再读盘（按 (根, 后缀) 记一份）；答的与头一回逐份相同。
#[test]
fn walking_the_same_repo_root_twice_reads_the_disk_once() {
    let root = addr::repo_root().join("src/common/guard-core");
    let first = walk_tree(&root, &["rs"]);
    assert!(
        first.iter().any(|(p, _)| p.ends_with("lib.rs")),
        "夹具坏了：没走到 lib.rs"
    );
    let before = WALK_READS.with(|n| n.get());
    let second = walk_tree(&root, &["rs"]);
    let after = WALK_READS.with(|n| n.get());
    assert_eq!(after - before, 0, "第二趟又读了 {} 份盘", after - before);
    assert_eq!(first, second, "第二趟答的与头一回不同");
    // 对照：换一组后缀是另一问，照读。
    let _ = walk_tree(&root, &["toml"]);
    assert!(
        WALK_READS.with(|n| n.get()) > after,
        "换了后缀也没读盘 —— 计数坏了，上面那个 0 不携带信息"
    );
}

/// 仓外的根（临时目录）不记：改了再走看得见（判据自己造的夹具树每回都是新的）。
#[test]
fn a_root_outside_the_repo_is_walked_afresh_every_time() {
    let d = std::env::temp_dir().join(format!("gcore-walk-fresh-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("建临时目录");
    std::fs::write(d.join("a.rs"), "fn a() {}\n").expect("写夹具");
    let one = walk_tree(&d, &["rs"]).len();
    std::fs::write(d.join("b.rs"), "fn b() {}\n").expect("写夹具");
    let two = walk_tree(&d, &["rs"]).len();
    let _ = std::fs::remove_dir_all(&d);
    assert_eq!((one, two), (1, 2), "仓外的根被记住了，改了之后读到的是旧的");
}
