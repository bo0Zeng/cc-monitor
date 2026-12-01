use super::*;

/// 仓根。**只跳一级**（`src/frontend/shell` 的上级就是仓根，那是 cargo 给的事实）。
fn fg_repo_root() -> std::path::PathBuf {
    guard_core::addr::repo_root().to_path_buf()
}

/// **活引用语料面**：`src` ＋ `tests` 两棵互不包含的根，按
/// [`counts_as_live_reference_site`] 筛过之后剩下的 `(仓根相对路径, 原文)`。
///
/// # 🔴 为什么要**明写摘掉本条自己那两份文件**
///
/// 本模块与它的判词里都会写出夹具的基名（头注里那句「现打 10 处活引用全是 `.ts`」
/// 就点了那份夹具的名字），而下面 [`every_fixture_has_a_live_reference`] 的
/// 豁免登记表里也会写夹具路径。不摘的话：
///
/// | 不摘的后果 | 症状 |
/// |---|---|
/// | 头注点了某份夹具的名字 | 那份夹具**永远有活引用** ⇒ 它成不了孤儿 ⇒ 本条对它恒绿 |
/// | 豁免表里登记一份孤儿 | 登记这个动作**本身**把它变成「有引用」⇒ 它掉出孤儿集 ⇒ 保鲜自检当场红 ⇒ **豁免永远登不进来** |
///
/// 第二行尤其要紧：它会让「登记豁免」这条出路**结构上不可用**，
/// 于是下一个人只剩「把判据改松」这一条路 —— 那是本仓最怕的结局。
///
/// ⇒ 走 [`guard_core::scan_tree_excluding`] 的**明写名单**：它**摘不到就 panic**，
/// 所以这两份文件改名 / 搬家会当场出声，而不是安静地回到人群里。
/// （`file!()` 那条自摘的路在本仓**不生效** —— 那个原语的头注整段在讲这件事。）
fn live_reference_corpus() -> Vec<(String, String)> {
    let root = fg_repo_root();
    let mut out: Vec<(String, String)> = Vec::new();
    for (sub, excluded) in [
        ("src", &[] as &[&str]),
        (
            "tests",
            &["shell/fixture_guard.rs", "shell/fixture_guard_tests.rs"],
        ),
    ] {
        for (p, src) in guard_core::scan_tree_excluding(&root.join(sub), &[] as &[&str], excluded) {
            let rel = p
                .strip_prefix(&root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            if !counts_as_live_reference_site(&rel) {
                continue;
            }
            out.push((rel, src));
        }
    }
    out
}

/// ★★ **`tests/__fixtures__/` 里每一份夹具都得有人在用。**
///
/// 头注（病 · 死值验读数 · 买到什么 · 买不到什么 · 三条排除各自的理由）住生产侧模块
/// `fixture_guard.rs`。**这里不抄第二份。**
#[test]
fn every_fixture_has_a_live_reference() {
    // 没有豁免表：孤儿夹具一份都不许有。
    let root = fg_repo_root();
    let fixtures = files_under(&root.join(FIXTURE_DIR), &root);

    // ★ 抽取器自检 1：人群空集 ⇒ 下面那条相等在「两边都空」上成立。
    //   它挡的是「目录路径写错 / 目录被搬走」这一形（那一形按构造只会让人群变空）。
    assert!(
        !fixtures.is_empty(),
        "`{FIXTURE_DIR}` 下一份文件都没枚举到 —— 目录搬走了 / 路径写错了 / 遍历器坏了。\n\
         这一格非红不可：人群空集时下面那条相等**零命中地成立**，\n\
         而它宣布的结论恰好是「没有孤儿夹具」。"
    );

    let corpus = live_reference_corpus();
    // ★ 抽取器自检 2：语料面塌了 ⇒ 每一份夹具都会被判成孤儿（**安全方向**，会红），
    //   但失败文案会指错修法。所以这一格单独放在前面，让它自己说话。
    assert!(
        corpus.len() >= 900,
        "活引用语料面只收到 {} 份文件 —— 它坏了（2026-09-22 现打 996 份：\n\
         `src` ＋ `tests` 两棵根下的 1413 份文本文件，减掉三条排除与本条自己那两份）。\n\
         下面那条相等此刻会把每一份夹具都报成孤儿，而那是量具坏了，不是盘面坏了。",
        corpus.len()
    );

    // ★ 抽取器自检 3（**阴性对照，跑在真语料上**）：谓词得会说「不」。
    //   `is_named_in` 若被改成恒真，上面两条地板都照样过，而孤儿集会恒空 ⇒ 恒绿。
    //   ⇒ 拿一个**按构造不可能存在**的基名去问真语料，必须一处都不命中。
    let impossible = format!("zz{u}no{u}such{u}fixture{u}anywhere.bin", u = "-");
    assert!(
        !corpus.iter().any(|(_, src)| is_named_in(&impossible, src)),
        "一个按构造不存在的基名在真语料里命中了 —— `is_named_in` 恒真，\n\
         那么下面的孤儿集恒空、本条恒绿。"
    );

    let orphans: Vec<String> = fixtures
        .iter()
        .filter(|rel| {
            let base = rel.rsplit('/').next().unwrap_or(rel);
            !corpus.iter().any(|(_, src)| is_named_in(base, src))
        })
        .cloned()
        .collect();

    assert!(
        orphans.is_empty(),
        "这几份夹具在活树里**一处引用都没有**：\n  {}\n\n\
         「活树」＝ `src` ＋ `tests`，减掉夹具目录自己 · `tests/evidence/`（量具与记录）\n\
         · 纯散文（`.md` / `.txt`）—— 三条排除各自的理由在 `counts_as_live_reference_site` 头注里。\n\
         \n\
         ⇒ 两条出路，按优先级：\n\
         ① **把夹具删掉** —— 它的被测面多半已经退役了。这正是 `α3` 那一刀该做而\n\
            因为清单腐了没做成的事（按旧住址删 ⇒ 删了个不存在的文件，真文件静默留在盘上，\n\
            而它的正文里有真金额）；\n\
         ② **接上引用** —— 真有判据要用它就把它用起来。\n\
         ⚠ 只被 `tests/evidence/` 点着**不算活的**，这一条是承重的：\n\
            09-21 那份孤儿夹具就是只被那一棵点着（3 处），把它算进来本条对它就是瞎的。",
        orphans.join("\n  ")
    );
}

/// ★★ **活树里每一处夹具地址都得真有那份文件。**〔方向乙，甲的镜像〕
///
/// 它收的是另一半：**代码里点着一份盘上没有的夹具**。
/// 顺带给本族一个**非空的第二人群** —— 方向甲那张豁免表今天是空的，
/// 而一条只有空表的判据说不出「反向那半还在不在」。
#[test]
fn every_fixture_address_in_the_live_tree_still_exists() {
    // 没有悬空登记表。`tests/evidence/` 里点着已删夹具的是历史记录，
    // 按构造不在人群里（`counts_as_live_reference_site` 头注）。
    let root = fg_repo_root();
    let on_disk: std::collections::BTreeSet<String> = files_under(&root.join(FIXTURE_DIR), &root)
        .iter()
        .map(|rel| rel.rsplit('/').next().unwrap_or(rel).to_string())
        .collect();
    let corpus = live_reference_corpus();

    let mut addressed: Vec<(String, String)> = Vec::new();
    for (rel, src) in &corpus {
        for base in fixture_addresses(src) {
            addressed.push((rel.clone(), base));
        }
    }
    addressed.sort();
    addressed.dedup();

    // ★ 抽取器自检：人群塌了 ⇒ 下面那条相等在空集上成立。
    //   现打 2026-09-22：活树里 **5 份文件 / 5 条**（去重后；同一份文件点同一个基名算一条）。
    assert!(
        addressed.len() >= 4,
        "活树里只抽到 {} 条夹具地址 —— 抽取器坏了（2026-09-22 现打 5 条 / 5 份文件）。\n\
         针是从 `fixture_dir_leaf()` 运行期拆的，拆坏了这一格就整条空转。",
        addressed.len()
    );

    let newly: Vec<String> = addressed
        .iter()
        .filter(|(_, base)| !on_disk.contains(base))
        .map(|(p, b)| format!("  {p}  点着 `{b}`，而 `{FIXTURE_DIR}` 下没有这份文件"))
        .collect();
    assert!(
        newly.is_empty(),
        "活树里这几处夹具地址**悬空**了：\n{}\n\n\
         ⇒ 两条出路：把那份夹具补回来，或者把点它的那一行改对 / 删掉。\n\
         ⚠ 这一形正是 `α3` 那一刀的病根的镜像：那一次是**清单**里的住址腐了\n\
         （写 `src/__fixtures__/`、真住址是 `tests/__fixtures__/`）⇒ 按旧住址删，\n\
         删了个不存在的文件，而真文件静默留在盘上。地址腐掉不会自己出声。",
        newly.join("\n")
    );
}

/// ★ 上面两条的**活体夹具** —— 它们在真树上今天都是绿的，而「今天该是空集」
/// 那种格是**空真**：抽取器死了照样是空集。
/// ⇒ 这里把四个抽取器逐格切开，**正反各喂一遍**，并把
/// `files_under` 头注里那条「为什么不能走共享原语」钉成机检。
#[test]
fn the_fixture_scanner_can_tell_an_orphan_from_none() {
    let root = fg_repo_root();

    // ① 🔴 **为什么非要自带遍历器**：同一个真目录，本函数看得见二进制，
    //    共享原语（只收文本语料）看不见 ⇒ 两个份数**必须不相等**。
    //    哪天原语补了字节档，这一格会红，那时 `files_under` 就该退役。
    let icons = root.join("src/shared/icons");
    let by_path = files_under(&icons, &root);
    let by_text = guard_core::scan_tree_excluding(&icons, &[] as &[&str], &[]);
    assert!(
        by_path.len() > by_text.len(),
        "路径遍历（{}）没比文本语料遍历（{}）多 —— 要么那个目录里已经没有二进制文件了，\n\
         要么共享原语补了字节档。两种情形都要回去读 `files_under` 头注：\n\
         它存在的**唯一**理由就是「二进制孤儿夹具不许按构造看不见」。",
        by_path.len(),
        by_text.len()
    );

    // ② 遍历真的递归（夹具目录哪天长出子目录，里面的孤儿也得进人群）。
    let nested = files_under(&root.join("tests/frontend/shell"), &root);
    assert!(
        nested.iter().any(|p| p.matches('/').count() >= 3),
        "遍历没递归进子目录 —— 夹具目录一旦分层，里面的孤儿就整批掉出人群"
    );

    // ③ 「活引用来源」的三条排除，逐条正反各一。
    assert!(counts_as_live_reference_site(
        "tests/frontend/ui/scale2-height-corpus.ts"
    ));
    assert!(counts_as_live_reference_site(
        "src/frontend/shell/src/lib.rs"
    ));
    assert!(
        !counts_as_live_reference_site(&format!("{FIXTURE_DIR}/whatever.jsonl")),
        "夹具目录自己被算成了活引用来源 —— 夹具互相点名会让整族恒绿"
    );
    assert!(
        !counts_as_live_reference_site("tests/evidence/CP-copy-judges.py"),
        "`tests/evidence/` 被算成了活引用来源 —— 09-21 那份孤儿夹具就是只被它点着的"
    );
    for e in PROSE_EXTENSIONS {
        assert!(
            !counts_as_live_reference_site(&format!("tests/evidence-like/a{e}")),
            "纯散文 `{e}` 被算成了活引用来源 —— 一句话读不了一份夹具"
        );
    }

    // ④ `is_named_in`：命中与不命中都要成立（恒真 / 恒假都会让上面两条瞎掉）。
    let base = format!("zz{u}probe{u}corpus.jsonl", u = "-");
    assert!(is_named_in(&base, &format!("const F = \"__x__/{base}\";")));
    assert!(!is_named_in(&base, "const F = \"__x__/other.jsonl\";"));

    // ⑤ `fixture_addresses`：三形都收得到，而「指目录」那一形**不收**。
    let leaf = fixture_dir_leaf();
    let one = format!("resolve(__dirname, \"{leaf}/{base}\")");
    assert_eq!(fixture_addresses(&one), vec![base.clone()], "紧挨形没收到");
    let two = format!("import x from \"../{leaf}/{base}?raw\";");
    assert_eq!(fixture_addresses(&two), vec![base.clone()], "相对形没收到");
    let three = format!("语料住 `{FIXTURE_DIR}/{base}`（69 条）");
    assert_eq!(
        fixture_addresses(&three),
        vec![base.clone()],
        "写全形没收到"
    );
    let dir_only = format!("mkdirSync(resolve(ROOT, \"{FIXTURE_DIR}\"))");
    assert_eq!(
        fixture_addresses(&dir_only),
        Vec::<String>::new(),
        "「指这个目录」被误采成了一处夹具地址 —— 那一形一份文件都指不出来"
    );
    let slash_only = format!("re = r\"/{leaf}/\"");
    assert_eq!(
        fixture_addresses(&slash_only),
        Vec::<String>::new(),
        "空 token 被收进来了 —— 真树上会多出 4 处假悬空"
    );
}

/// ★★ **夹具说谁在读它，那份判据就得在、且真点着它。**
///
/// 跨语言金样的「说明」写着「Rust：<判据> 现产对拍 · TS：<判据> 读同一份」，读的人照它以为两侧都有人守着；
/// 点名的那份删了、改名了，或者从没读过这份金样，说明照旧这么写 ⇒ 实际只有一侧在比。
/// 人群：夹具目录下每份文本夹具的自述（[`self_description`]）里点名的 `tests/…` 判据文件（[`named_test_files`]）；
/// 每一个都得在盘上、且全文写着这份夹具的文件名。
#[test]
fn every_reader_a_fixture_names_exists_and_names_it() {
    let root = fg_repo_root();
    let mut named = 0usize;
    let mut bad: Vec<String> = Vec::new();
    for rel in files_under(&root.join(FIXTURE_DIR), &root) {
        let Ok(text) = std::fs::read_to_string(root.join(&rel)) else {
            continue; // 二进制夹具没有自述
        };
        let base = rel.rsplit('/').next().unwrap_or(&rel);
        for reader in named_test_files(&self_description(&rel, &text)) {
            named += 1;
            match std::fs::read_to_string(root.join(&reader)) {
                Err(_) => bad.push(format!("  {rel} 说 `{reader}` 读它，盘上没有这份")),
                Ok(src) if !is_named_in(base, &src) => bad.push(format!(
                    "  {rel} 说 `{reader}` 读它，那份一处都没写 `{base}`"
                )),
                Ok(_) => {}
            }
        }
    }
    // 抽取器自检：人群塌了 ⇒ 下面那条在空集上成立（现打 29 处）。
    assert!(
        named >= 25,
        "夹具自述里只抽到 {named} 处点名的判据文件 —— 抽取器坏了（`self_description` · `named_test_files`）"
    );
    assert!(
        bad.is_empty(),
        "这几份夹具的自述点名的读者不属实：\n{}\n\n⇒ 补上真读者（那份判据真去读它），或者把说明改成实际在读的那几份。",
        bad.join("\n")
    );
}

/// 上面那条的两个抽取器正反各喂一遍（恒空 · 恒收都会让它瞎掉）。
#[test]
fn the_reader_extractors_take_only_what_a_fixture_says_about_itself() {
    let golden = r#"{ "说明": ["Rust：tests/frontend/shell/fixture_guard_tests.rs::the_reader_extractors_take_only_what_a_fixture_says_about_itself 现产。", "TS（tests/frontend/ui/b.vitest.ts）读同一份；规则住 src/backend/c.rs。"], "cases": { "p": "tests/backend/not_a_reader.rs" } }"#;
    let desc = self_description("tests/__fixtures__/x.golden.json", golden);
    assert!(
        !desc.contains("not_a_reader"),
        "正文里的路径被当成了自述：{desc}"
    );
    assert_eq!(
        named_test_files(&desc),
        vec![
            "tests/frontend/shell/fixture_guard_tests.rs".to_string(),
            "tests/frontend/ui/b.vitest.ts".to_string()
        ]
    );
    let script = "#!/bin/sh\n# 假的 x（判据 `tests/backend/d_tests.rs` 用）。\n# 第二行。\necho tests/backend/e_tests.rs\n";
    assert_eq!(
        named_test_files(&self_description("tests/__fixtures__/fake-x.sh", script)),
        vec!["tests/backend/d_tests.rs".to_string()]
    );
    assert!(
        named_test_files("见 ../tests/backend/f_tests.rs 与 tests/backend/ · tests/x.txt")
            .is_empty(),
        "相对写法 · 目录 · 非源码后缀被收进来了"
    );
}

/// 图标一个家：壳打包要的每一颗（`bundle.icon` · 安装包图标）与文件窗口程序那一颗都取 `src/shared/icons/` 里那一组，
/// 壳目录底下不再留一份（留着就是同一组图标两个家）。
#[test]
fn every_icon_the_shell_and_the_file_window_use_lives_in_the_shared_set() {
    let root = fg_repo_root();
    let shell = root.join("src/frontend/shell");
    let shared = root.join("src/shared/icons");
    let conf: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(shell.join("tauri.conf.json")).expect("读得到 tauri.conf.json"),
    )
    .expect("tauri.conf.json 是 JSON");
    let bundle = &conf["bundle"];
    let mut named: Vec<String> = bundle["icon"]
        .as_array()
        .expect("bundle.icon 是一张表")
        .iter()
        .map(|v| v.as_str().expect("图标路径是字串").to_string())
        .collect();
    named.push(
        bundle["windows"]["nsis"]["installerIcon"]
            .as_str()
            .expect("安装包图标写着")
            .to_string(),
    );
    for n in &named {
        let p = shell.join(n);
        let real = p
            .canonicalize()
            .unwrap_or_else(|e| panic!("`{n}` 指的那一颗不在（{e}）"));
        assert!(
            real.starts_with(shared.canonicalize().expect("src/shared/icons 在")),
            "`{n}` 不在共用那一组里（{}）",
            real.display()
        );
    }
    assert!(
        named.iter().any(|n| n.ends_with(".ico")),
        "Windows 那一颗 .ico 要列在 bundle.icon 里：tauri_build 编资源与运行期缺省窗口图标都照它找"
    );
    let filewin_build = std::fs::read_to_string(root.join("src/frontend/filewin/build.rs"))
        .expect("读得到文件窗口的构建脚本");
    assert!(
        guard_core::find_pinned(&filewin_build, ".join(\"shared\")").is_ok()
            && guard_core::find_pinned(&filewin_build, ".join(\"icons\")").is_ok(),
        "文件窗口程序的图标要从共用那一组取"
    );
    let shell_build = std::fs::read_to_string(shell.join("build.rs")).expect("读得到壳的构建脚本");
    assert!(
        guard_core::find_pinned(&shell_build, ".window_icon_path(").is_ok(),
        "壳交给 tauri_build 的 Windows 资源要显式给图标路径（缺省读壳目录里的 icons/icon.ico）"
    );
    // 只看文件（空目录 git 不收，编译机上同步留下的空壳不算一份）。
    let left = files_under(&shell.join("icons"), &root);
    assert!(
        left.is_empty(),
        "壳目录底下还留着图标：{left:?} —— 同一组图标两个家"
    );
}
