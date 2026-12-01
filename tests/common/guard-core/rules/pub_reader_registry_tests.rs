//! **`pub` 项要有产品读者** —— 判据。
//!
//! - **人群**：后端（`src/backend`）· 壳（`src/frontend/shell/src`）· 共享 crate（`src/common/*/src`，[`TEST_INFRA`] 那几个除外：
//!   它们在每一份引它的 `Cargo.toml` 里都只在 `[dev-dependencies]`，或是只由 `test-support` 特性打开的 optional 依赖，
//!   或是被同样只为测试被引的包（[`TEST_ONLY`]）当普通依赖，整个 crate 是测试基础设施；这一句由 [`the_excluded_crates_are_pulled_in_only_for_tests`] 从各 `Cargo.toml` 现读核）的生产段里每一个 `pub` 项
//!   （`fn` · `const` · `static` · `struct` · `enum` · `type` · `trait`；`pub(crate)` 不在内 —— 那一档有编译器的 `dead_code`）。
//!   生产段 ＝ `guard_core::production_code` 剥过的那一份；整份被 `#[cfg(test)] mod x;` 收进测试构建的文件不算；
//!   带 `cfg(test)` / `cfg(any(test, …))` 属性的项不算。
//! - **读者面**：人群那几棵 ＋ 文件窗口（`src/frontend/filewin/src`，它链共享 crate）的生产段；收场核心（`src/common/life-core`）的项另算
//!   开发调度（`src/devsched`，经 path 依赖只链它）的生产段（[`DEVSCHED_LINKED`]）。
//! - **判**：项名作为整词在读者面里出现的次数减去定义那一次 ＝ 读者数；零 ⇒ 必须在 [`EXEMPT`] 里（写理由），否则红。
//! - **豁免表两向**：表里每一行都还在、而且还是零读者（有了读者就该摘掉 —— 自退役）。
//!
//! # 买不到
//!
//! - 按名字数：别处有同名的东西（同名方法 · 字符串里提到）就算有读者 —— 只会漏判，不会误判。
//! - 不看可见性该不该更窄（有读者的 `pub` 只在本包里读也不判）。

use guard_core::addr::repo_root;
use std::collections::{BTreeMap, BTreeSet};

/// 开发调度（`src/devsched`）经 path 依赖链的那一个共享 crate：它的项也数开发调度生产段里的读者。
const DEVSCHED_LINKED: &str = "src/common/life-core/";

/// 零读者而留着的那几项：`(文件, 项名, 理由)`。
const EXEMPT: &[(&str, &str, &str)] = &[
    (
        "src/backend/agents/codex/sign_in.rs",
        "DEVICE_ARGS",
        "Codex 显示码登录那一形：读者是核心登录面多一形「显示码」那一下",
    ),
    (
        "src/backend/agents/codex/sign_in.rs",
        "device_prompt",
        "Codex 显示码登录认链接与码：读者同上",
    ),
    (
        "src/common/cmd-wire/src/phone.rs",
        "ConfigHost",
        "导入的 ssh 配置里的一台：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust/config_text.rs`，后端那棵 workspace，不在扫描面里）与从它生成的 Kotlin 类",
    ),
    (
        "src/backend/deploy/machine.rs",
        "mark_signed_in",
        "用密码登着的那一行：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust/resident.rs`，不在扫描面里）",
    ),
    (
        "src/common/cmd-wire/src/phone.rs",
        "AttachDo",
        "手机核心与 Kotlin 之间附件那一口的进口形：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust/attach.rs`，后端那棵 workspace，不在扫描面里）与从它生成的 Kotlin 类",
    ),
    (
        "src/common/cmd-wire/src/phone.rs",
        "AttachDone",
        "手机核心与 Kotlin 之间附件那一口的回值：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust/attach.rs`，不在扫描面里）与从它生成的 Kotlin 类",
    ),
    (
        "src/common/cmd-wire/src/phone.rs",
        "AttachShown",
        "手机核心与 Kotlin 之间的`attach` 那一件：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust/attach.rs`，不在扫描面里）与从它生成的 Kotlin 类",
    ),
    (
        "src/common/cmd-wire/src/files/transfer.rs",
        "Pulled",
        "分块下载的结局：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust/transfer.rs`，后端那棵 workspace，不在扫描面里）",
    ),
    (
        "src/common/cmd-wire/src/keys.rs",
        "from_token",
        "一下的记号读回一下（JNI 两侧同一形）：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust/keys.rs`，后端那棵 workspace，不在扫描面里）",
    ),
    (
        "src/common/cmd-wire/src/keys.rs",
        "presses_of",
        "送进终端的字节认回几下（旧按钮迁移）：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust/keys.rs`，后端那棵 workspace，不在扫描面里）",
    ),
    (
        "src/common/cmd-wire/src/phone.rs",
        "LinkLine",
        "手机核心与 Kotlin 之间那一层的`state` 那一件：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust`，不在扫描面里）与从它生成的 Kotlin 类",
    ),
    (
        "src/common/cmd-wire/src/phone.rs",
        "DeployEnd",
        "手机核心与 Kotlin 之间那一层的`deploy` 那一件：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust`，不在扫描面里）与从它生成的 Kotlin 类",
    ),
    (
        "src/common/cmd-wire/src/phone.rs",
        "BatchLine",
        "手机核心与 Kotlin 之间那一层的`batch` 那一件：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust`，不在扫描面里）与从它生成的 Kotlin 类",
    ),
    (
        "src/common/cmd-wire/src/phone.rs",
        "BatchKeep",
        "手机核心与 Kotlin 之间那一层的`batch_keep` 那一件：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust`，不在扫描面里）与从它生成的 Kotlin 类",
    ),
    (
        "src/common/cmd-wire/src/phone.rs",
        "LocalAsk",
        "手机核心与 Kotlin 之间那一层的`batch_local` 那一件：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust`，不在扫描面里）与从它生成的 Kotlin 类",
    ),
    (
        "src/common/cmd-wire/src/phone.rs",
        "LocalOpened",
        "手机核心与 Kotlin 之间那一层的本机那一份开好了的答：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust`，不在扫描面里）与从它生成的 Kotlin 类",
    ),
    (
        "src/common/cmd-wire/src/phone.rs",
        "KeyPair",
        "手机核心与 Kotlin 之间那一层的现生成的一把钥匙：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust`，不在扫描面里）与从它生成的 Kotlin 类",
    ),
    (
        "src/common/cmd-wire/src/phone.rs",
        "DialPlan",
        "手机核心与 Kotlin 之间那一层的照机器表组拨号的结局：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust`，不在扫描面里）与从它生成的 Kotlin 类",
    ),
    (
        "src/common/cmd-wire/src/phone.rs",
        "MachineCheck",
        "手机核心与 Kotlin 之间那一层的编辑页判一台：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust`，不在扫描面里）与从它生成的 Kotlin 类",
    ),
    (
        "src/common/cmd-wire/src/phone.rs",
        "BatchAnswer",
        "手机核心与 Kotlin 之间那一层的同名那一问的答：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust`，不在扫描面里）与从它生成的 Kotlin 类",
    ),
    (
        "src/comms/resident-client/feed.rs",
        "set_transport",
        "手机那一侧一台常驻流的口：读者是手机嵌的 Rust 核心（`src/mobile/core-rs`，后端那棵 workspace，不在 monitor 的扫描面里）与本 crate 的判据",
    ),
    (
        "src/common/batch-core/src/lib.rs",
        "CMD_STOP",
        "手机那一侧停一组发的命令名：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust/batch.rs`，后端那棵 workspace，不在扫描面里）",
    ),
    (
        "src/common/batch-core/src/lib.rs",
        "BATCH_BUDGET",
        "手机那一侧一组那一问等多久：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust/batch.rs`，不在扫描面里）；桌面那一组交本机后端代跑，不再读它",
    ),
    (
        "src/common/batch-core/src/lib.rs",
        "delete_plan",
        "手机删一组的计划：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust/batch.rs`，不在扫描面里）与本 crate 的判据；桌面那一组交本机后端代跑",
    ),
    (
        "src/common/batch-core/src/lib.rs",
        "chmod_plan",
        "手机改权限一组的计划：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust/batch.rs`，不在扫描面里）与本 crate 的判据；桌面那一组交本机后端代跑",
    ),
    (
        "src/common/batch-core/src/lib.rs",
        "cut_left_line",
        "手机下载一组断开那一行（逐项拉只在手机那一圈）：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust/batch.rs`，不在扫描面里）与本 crate 的判据",
    ),
    (
        "src/common/batch-core/src/lib.rs",
        "local_clashes",
        "手机下到本机那一组的同名清单：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust/batch.rs`，不在扫描面里）与本 crate 的判据",
    ),
    (
        "src/common/batch-core/src/lib.rs",
        "keep_both_name",
        "手机下到本机答「保留两份」那一份的起名：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust/batch.rs`，不在扫描面里）与本 crate 的判据",
    ),
    (
        "src/common/cmd-wire/src/phone.rs",
        "PhoneMenu",
        "手机文件页选中这几项那一份菜单：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust/menu.rs`，不在扫描面里），另有从它生成的 Kotlin 类",
    ),
    (
        "src/common/cmd-wire/src/sessions/record/mod.rs",
        "BODY_TAGS",
        "`t` 的闭集（解不开的那一条分「没见过」与「形状变了」）：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust/record.rs`，不在扫描面里）与本 crate 的判据",
    ),
    (
        "src/common/cmd-wire/src/sessions/record/mod.rs",
        "records_cell",
        "哪几条回包带记录、在哪一列：读者是手机嵌的 Rust 核心（`src/mobile/core-rs/rust/record.rs`，不在扫描面里）与本 crate 的回包金样判据",
    ),
    (
        "src/backend/lib.rs",
        "CC_MONITOR_BUILD_STAMP",
        "`#[used]` ＋ `#[no_mangle]` 的身份戳：读者是二进制字节（部署 · 内嵌 · 远端见证按字节扫 `STAMP_OPEN`），不是源码里的名字",
    ),
    (
        "src/common/acct-core/src/lib.rs",
        "AUTH_KINDS",
        "鉴权方式的闭集：判定单家表 J16 拿它与界面那一份联合逐个对拍，产品逻辑按单个常量读",
    ),
    (
        "src/common/cmd-wire/src/machine.rs",
        "KEYS_NOT_NAMES",
        "机器键里不能当名字的那几个：读者是界面，经 `payload_judgment_rules.rs` 现生成进 `judgment-rules.ts`，由 `chan-caller.ts::machineName` 读",
    ),
    (
        "src/common/copy-core/src/lib.rs",
        "copy_matches",
        "共享 crate 给各包测试按文案键断言的口子：读者是别的包的测试，收不进本 crate 的 `cfg(test)`",
    ),
    (
        "src/common/copy-core/src/lib.rs",
        "table_on_disk",
        "盘上那几份并成的一张：今天的读者是 copy-core · copy-table 的判据（盘上并成的与内嵌的那一张对拍）；\
         内嵌那一张退役、没装表改读盘上那几份时它就有生产读者，那时摘掉这一行",
    ),
    (
        "src/backend/common/id.rs",
        "set_version",
        "叶子交版本号的口：读者是后端二进制入口（入口头一件事交版本号）；入口接上之前照 `VERSION` 兜底，接上后摘掉这一行",
    ),
    (
        "src/common/creds-core/src/store.rs",
        "merge_account_key",
        "号表里一条带 key 的旧形的写法：写侧已不往 key 表写 key，读侧还认这一形，判据拿它造那份盘上文件；\
         读侧不再认旧形时连同它删",
    ),
];

const ITEM_KINDS: &[&str] = &["fn", "const", "static", "struct", "enum", "type", "trait"];

/// 一行若是 `pub` 项的定义 ⇒ 它的名字。
fn pub_item_name(line: &str) -> Option<&str> {
    let mut rest = line.trim_start().strip_prefix("pub ")?;
    for q in ["unsafe ", "async ", "extern \"C\" "] {
        rest = rest.strip_prefix(q).unwrap_or(rest);
    }
    let rest = rest.strip_prefix("const fn ").map_or_else(
        || {
            ITEM_KINDS
                .iter()
                .find_map(|k| rest.strip_prefix(k).and_then(|r| r.strip_prefix(' ')))
        },
        Some,
    )?;
    let end = rest
        .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .unwrap_or(rest.len());
    (end > 0).then(|| &rest[..end])
}

/// 定义前面紧挨着的属性里有没有 `cfg(test)` / `cfg(any(test, …))`。
fn test_gated(lines: &[&str], at: usize) -> bool {
    lines[..at]
        .iter()
        .rev()
        .map(|l| l.trim())
        .take_while(|l| l.starts_with("#[") || l.starts_with("///"))
        .any(|l| l.contains("cfg(test)") || l.contains("cfg(any(test"))
}

/// 一段生产代码里的整词计数。
fn words(text: &str, into: &mut BTreeMap<String, usize>) {
    for w in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
        if !w.is_empty() && !w.starts_with(|c: char| c.is_ascii_digit()) {
            *into.entry(w.to_string()).or_default() += 1;
        }
    }
}

/// 一棵源码树里被 `#[cfg(test)] mod x;` 整份收进测试构建的那几份（仓根相对路径）。
fn test_only_modules(files: &[(String, String)]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for (path, raw) in files {
        let dir = path.rsplit_once('/').map_or("", |(d, _)| d);
        let dir =
            if path.ends_with("/lib.rs") || path.ends_with("/mod.rs") || path.ends_with("/main.rs")
            {
                dir.to_string()
            } else {
                format!(
                    "{dir}/{}",
                    path.rsplit('/').next().unwrap().trim_end_matches(".rs")
                )
            };
        let lines: Vec<&str> = raw.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            let t = l.split("//").next().unwrap_or("").trim();
            let Some(name) = t
                .strip_prefix("mod ")
                .or_else(|| t.strip_prefix("pub mod "))
                .or_else(|| t.strip_prefix("pub(crate) mod "))
                .and_then(|r| r.split(';').next())
                .filter(|n| {
                    t.ends_with(';') && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                })
            else {
                continue;
            };
            let gated = lines[..i]
                .iter()
                .rev()
                .map(|l| l.trim())
                .take_while(|l| l.starts_with("#[") || l.starts_with("//"))
                .any(|l| l == "#[cfg(test)]");
            if gated {
                out.insert(format!("{dir}/{name}.rs"));
                out.insert(format!("{dir}/{name}/mod.rs"));
            }
        }
    }
    out
}

fn rs_files(rel: &str) -> Vec<(String, String)> {
    let root = repo_root();
    guard_core::scan_tree_excluding(&root.join(rel), &["rs"], &[])
        .into_iter()
        .map(|(p, s)| {
            let rel = p
                .strip_prefix(&root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/");
            (rel, s)
        })
        .collect()
}

/// 不进人群的共享 crate（目录名 ＝ 包名）：只给测试链的基础设施。
const TEST_INFRA: &[&str] = &["guard-core", "test-home"];

/// 只为测试被引的包：[`TEST_INFRA`] 加上同样只在测试里链的量具（`test-meters`，它把 `guard-core` 当普通依赖）。
/// 这几个包互相当普通依赖引不算漏出去；每一个都由 [`the_excluded_crates_are_pulled_in_only_for_tests`] 核。
const TEST_ONLY: &[&str] = &["guard-core", "test-home", "test-meters"];

/// 一份 `Cargo.toml` 里把 `krate` 引成了非测试依赖的那几行（`行号: 原文`）。认的三种形：`[*dev-dependencies]` 段里；
/// `[*dependencies]` 段里带 `optional = true`、且 `[features]` 里打开它的（`dep:<krate>` · `<krate>` · `<krate>/…` ·
/// `<krate>?/…`）只有 `test-support`、`default` 也不带 `test-support`；这份 `Cargo.toml` 自己的包也在 `test_only` 里。
/// 引法认 `<krate> = …` · `"<krate>" = …` · `<krate>.x = …` · 改名的 `package = "<krate>"` · 表头 `[….dependencies.<krate>]`；
/// `[workspace.dependencies]` 只是声明，不算引。
/// 买不到：别的包在普通依赖里打开这一份的 `test-support`（那一句住在别的 `Cargo.toml`，这里看不见）。
fn non_test_uses(toml: &str, krate: &str, test_only: &[&str]) -> Vec<String> {
    let names = |s: &str| {
        let k = s.trim().trim_matches('"');
        k == krate || k.starts_with(&format!("{krate}."))
    };
    let opens = |l: &str| {
        [
            format!("\"dep:{krate}\""),
            format!("\"{krate}\""),
            format!("\"{krate}/"),
            format!("\"{krate}?/"),
        ]
        .iter()
        .any(|p| l.contains(p.as_str()))
    };
    let mut section = String::new();
    let mut table_of: Option<usize> = None; // 表头 `[….dependencies.<krate>]` 那一行在 hits 里的下标
    let mut feature = String::new(); // `[features]` 里此刻那一个（多行数组续行归它）
    let mut hits: Vec<(usize, String, String, bool)> = Vec::new();
    let mut openers = Vec::new();
    let mut default_has_test_support = false;
    let mut own = String::new();
    for (i, raw) in toml.lines().enumerate() {
        let l = raw.split('#').next().unwrap_or("").trim();
        if l.starts_with('[') && !l.starts_with("[\"") && feature.is_empty() {
            section = l.trim_matches(|c| c == '[' || c == ']').trim().to_string();
            table_of = None;
            if let Some((sec, k)) = section.rsplit_once('.') {
                if sec.ends_with("dependencies") && names(k) {
                    hits.push((i + 1, raw.to_string(), sec.to_string(), false));
                    table_of = Some(hits.len() - 1);
                }
            }
            continue;
        }
        let (key, val) = l.split_once('=').unwrap_or(("", l));
        let squeezed: String = l.chars().filter(|c| !c.is_whitespace()).collect();
        if section == "package" && key.trim() == "name" && own.is_empty() {
            own = val.split('"').nth(1).unwrap_or("").to_string();
        }
        if section == "features" {
            if feature.is_empty() && !key.is_empty() {
                feature = key.trim().to_string();
            }
            if opens(l) {
                openers.push(feature.clone());
            }
            if feature == "default" && l.contains("\"test-support\"") {
                default_has_test_support = true;
            }
            if l.contains(']') {
                feature.clear();
            }
            continue;
        }
        if let Some(t) = table_of {
            if squeezed == "optional=true" {
                hits[t].3 = true;
            }
            continue;
        }
        let renamed = squeezed.contains(&format!("package=\"{krate}\""));
        if section.ends_with("dependencies")
            && section != "workspace.dependencies"
            && !key.is_empty()
            && (names(key) || renamed)
        {
            hits.push((
                i + 1,
                raw.to_string(),
                section.clone(),
                squeezed.contains("optional=true"),
            ));
        }
    }
    if test_only.contains(&own.as_str()) {
        return Vec::new();
    }
    let only_test_support =
        openers.iter().all(|k| k == "test-support") && !default_has_test_support;
    hits.into_iter()
        .filter(|(_, _, sec, optional)| {
            !(sec.ends_with("dev-dependencies") || (*optional && only_test_support))
        })
        .map(|(n, raw, _, _)| format!("{n}: {raw}"))
        .collect()
}

/// [`TEST_INFRA`] 那几个不进人群，凭的是「只为测试被引」：[`TEST_ONLY`] 每一个在各 `Cargo.toml`（跟踪着的，读树况的索引）里
/// 现读，不成立就红。
#[test]
fn the_excluded_crates_are_pulled_in_only_for_tests() {
    let root = repo_root();
    // 跟踪着的文件读树况（tests/scripts/tree-facts.sh 在本机写好；编译机上的树没有 .git，不问 git）
    let stage = root.join(".ccm-tree/stage");
    let raw = std::fs::read(&stage).unwrap_or_else(|e| {
        panic!(
            "读不到树况 {}（{e}）—— 先在本机跑 tests/scripts/tree-facts.sh",
            stage.display()
        )
    });
    let tomls: Vec<String> = String::from_utf8_lossy(&raw)
        .split('\0')
        .filter_map(|r| r.split_once('\t').map(|(_, p)| p.to_string()))
        .filter(|p| p == "Cargo.toml" || p.ends_with("/Cargo.toml"))
        .collect();
    assert!(
        tomls.len() > 30,
        "只列出 {} 份 Cargo.toml —— 列法坏了",
        tomls.len()
    );
    let mut bad = Vec::new();
    for krate in TEST_ONLY {
        let mut users = 0;
        for t in &tomls {
            let text = std::fs::read_to_string(root.join(t)).expect("读得动");
            if text
                .lines()
                .any(|l| l.trim().starts_with(&format!("{krate} =")))
            {
                users += 1;
            }
            bad.extend(
                non_test_uses(&text, krate, TEST_ONLY)
                    .into_iter()
                    .map(|l| format!("{t} · {krate} · {l}")),
            );
        }
        assert!(
            users > 3,
            "{krate} 只在 {users} 份 Cargo.toml 里被引 —— 认法坏了"
        );
    }
    assert!(
        bad.is_empty(),
        "这几处把不进人群的测试基础设施引成了非测试依赖（要么改回 dev 依赖 / test-support 特性，要么把它放回人群）：\n  {}",
        bad.join("\n  ")
    );
    // 正控：普通依赖 · 别的特性也打开它的 optional · 非 optional 都报；dev 段 · 只由 test-support 打开的 optional ·
    // 引它的包自己只为测试被引，都不报。
    let sample = "[features]\ntest-support = [\"dep:x\"]\n[dependencies]\nx = { path = \"a\", optional = true }\n[dev-dependencies]\nx = { path = \"a\" }\n[target.'cfg(unix)'.dev-dependencies]\nx.workspace = true\n";
    assert!(non_test_uses(sample, "x", &[]).is_empty());
    let loud =
        "[features]\nother = [\"dep:x\"]\n[dependencies]\nx = { path = \"a\", optional = true }\n";
    assert_eq!(non_test_uses(loud, "x", &[]).len(), 1);
    let plain = "[package]\nname = \"m\"\n[dependencies]\nx = \"1\"\n";
    assert_eq!(non_test_uses(plain, "x", &[]).len(), 1);
    assert!(non_test_uses(plain, "x", &["m"]).is_empty());
    // 别的写法也认：表头那一形 · 带引号的键 · 改名 · 段头后带注释 · 隐式特性与 `x/…` 打开它 · 多行特性数组 · default 带 test-support。
    for loud in [
        "[dependencies.x]\npath = \"a\"\n",
        "[target.'cfg(unix)'.dependencies.x]\npath = \"a\"\n",
        "[dependencies]\n\"x\" = \"1\"\n",
        "[dependencies]\nalias = { package = \"x\", path = \"a\" }\n",
        "[dependencies] # 注释\nx = \"1\"\n",
        "[features]\ntest-support = [\"dep:x\"]\nmore = [\"x/y\"]\n[dependencies]\nx = { optional = true }\n",
        "[features]\nmore = [\n  \"a\",\n  \"x?/y\",\n]\n[dependencies]\nx = { optional=true }\n",
        "[features]\ndefault = [\"test-support\"]\ntest-support = [\"dep:x\"]\n[dependencies]\nx = { optional = true }\n",
        "[dependencies.x]\noptional = true\n[features]\nother = [\"x\"]\n",
    ] {
        assert_eq!(non_test_uses(loud, "x", &[]).len(), 1, "该报却没报：\n{loud}");
    }
    for quiet in [
        "[workspace.dependencies]\nx = { path = \"a\" }\n",
        "[dev-dependencies.x]\npath = \"a\"\n",
        "[features]\ntest-support = [\n  \"dep:x\",\n]\n[dependencies.x]\npath = \"a\"\noptional = true\n",
    ] {
        assert!(non_test_uses(quiet, "x", &[]).is_empty(), "不该报却报了：\n{quiet}");
    }
}

fn population_roots() -> Vec<String> {
    let mut v = vec![
        "src/backend".to_string(),
        "src/frontend/shell/src".to_string(),
    ];
    for (path, _) in rs_files("src/common") {
        let mut parts = path.split('/');
        let (_, _, krate) = (parts.next(), parts.next(), parts.next().unwrap_or(""));
        let root = format!("src/common/{krate}/src");
        if !TEST_INFRA.contains(&krate) && !v.contains(&root) {
            v.push(root);
        }
    }
    v
}

/// ★ 零读者的 `pub` 项（豁免表之外的）：`(文件, 项名)`。`population` 是要判的那几份，`readers` 是读者面（都已是生产段）。
fn zero_reader_items(population: &[(String, String)], readers: &[String]) -> Vec<(String, String)> {
    let mut count = BTreeMap::new();
    for r in readers {
        words(r, &mut count);
    }
    let mut out = Vec::new();
    for (path, prod) in population {
        let lines: Vec<&str> = prod.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            let Some(name) = pub_item_name(l) else {
                continue;
            };
            if test_gated(&lines, i) {
                continue;
            }
            if count.get(name).copied().unwrap_or(0) <= 1 {
                out.push((path.clone(), name.to_string()));
            }
        }
    }
    out
}

fn production(files: Vec<(String, String)>) -> Vec<(String, String)> {
    let gated = test_only_modules(&files);
    files
        .into_iter()
        .filter(|(p, _)| !gated.contains(p))
        .map(|(p, s)| (p, guard_core::production_code(&s)))
        .collect()
}

#[test]
fn every_pub_item_has_a_product_reader_or_a_registered_reason() {
    let population: Vec<(String, String)> = population_roots()
        .iter()
        .flat_map(|r| production(rs_files(r)))
        .collect();
    let mut readers: Vec<String> = population.iter().map(|(_, s)| s.clone()).collect();
    readers.extend(
        production(rs_files("src/frontend/filewin/src"))
            .into_iter()
            .map(|(_, s)| s),
    );
    assert!(
        population.len() > 300,
        "人群只有 {} 份 —— 扫描坏了",
        population.len()
    );
    let items: usize = population
        .iter()
        .map(|(_, s)| s.lines().filter(|l| pub_item_name(l).is_some()).count())
        .sum();
    assert!(items > 500, "只认出 {items} 个 `pub` 项 —— 认法坏了");

    // 开发调度（自己一棵工作区）经 path 依赖只链收场核心：它的生产段只算收场核心那几项的读者
    // （别的共享 crate 它不链，同名的词不该替它们作读者）
    let (core, rest): (Vec<(String, String)>, Vec<(String, String)>) = population
        .iter()
        .cloned()
        .partition(|(f, _)| f.starts_with(DEVSCHED_LINKED));
    let mut core_readers = readers.clone();
    core_readers.extend(
        production(rs_files("src/devsched"))
            .into_iter()
            .map(|(_, s)| s),
    );
    let mut zero = zero_reader_items(&rest, &readers);
    zero.extend(zero_reader_items(&core, &core_readers));
    let exempt: BTreeSet<(String, String)> = EXEMPT
        .iter()
        .map(|(f, n, _)| ((*f).to_string(), (*n).to_string()))
        .collect();
    let unregistered: Vec<String> = zero
        .iter()
        .filter(|z| !exempt.contains(*z))
        .map(|(f, n)| format!("{f} · {n}"))
        .collect();
    assert!(
        unregistered.is_empty(),
        "这几个 `pub` 项在生产代码里没有读者（只被测试读也算零）：删，或收进 `#[cfg(test)]`，或登记进豁免表写清为什么：\n  {}",
        unregistered.join("\n  ")
    );
    let zero: BTreeSet<(String, String)> = zero.into_iter().collect();
    let stale: Vec<String> = EXEMPT
        .iter()
        .filter(|(f, n, _)| !zero.contains(&((*f).to_string(), (*n).to_string())))
        .map(|(f, n, _)| format!("{f} · {n}"))
        .collect();
    assert!(
        stale.is_empty(),
        "豁免表里这几行已经有读者了 / 不在了 —— 摘掉：\n  {}",
        stale.join("\n  ")
    );
    assert!(
        EXEMPT.iter().all(|(_, _, why)| why.chars().count() >= 8),
        "豁免表每一行都要写理由"
    );
}

/// 正控：认法与判法在一段手写样本上各咬一次（有读者的不报、只被测试读的报、`cfg(test)` 的不算、`pub(crate)` 不在人群里）。
#[test]
fn the_detector_bites_on_a_hand_written_sample() {
    let lib = "pub fn used_once() {}\npub fn read_by_tests_only() {}\n#[cfg(any(test, feature = \"fixtures\"))]\npub fn fixture() {}\npub(crate) fn inner() {}\npub const SHOWN: u8 = 1;\npub struct Lonely;\n";
    let user = "fn main() { used_once(); let _ = SHOWN; }";
    let pop = vec![("x/lib.rs".to_string(), lib.to_string())];
    let got = zero_reader_items(&pop, &[lib.to_string(), user.to_string()]);
    assert_eq!(
        got,
        [
            ("x/lib.rs".to_string(), "read_by_tests_only".to_string()),
            ("x/lib.rs".to_string(), "Lonely".to_string())
        ]
    );
    let files = vec![
        (
            "a/src/lib.rs".to_string(),
            "#[cfg(test)]\nmod helpers;\nmod real;\n".to_string(),
        ),
        (
            "a/src/m.rs".to_string(),
            "#[cfg(test)]\npub(crate) mod deep;\n".to_string(),
        ),
    ];
    let gated = test_only_modules(&files);
    assert!(
        gated.contains("a/src/helpers.rs")
            && gated.contains("a/src/m/deep.rs")
            && !gated.contains("a/src/real.rs")
    );
    assert_eq!(
        pub_item_name("    pub const fn derive(x: u8) -> u8 {"),
        Some("derive")
    );
    assert_eq!(pub_item_name("pub(crate) fn no()"), None);
}
