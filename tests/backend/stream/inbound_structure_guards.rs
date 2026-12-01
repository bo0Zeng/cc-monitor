/// ★ 本文件**不许出现任何 `observe::`**。
///
/// 头注宣称了这条，但 D 审计指出它**没有机检** —— 当时的分层判据
/// 只遍历 `src/observe` 与 `src/control`，顶层的入方向（今天是 `stream/inbound/` 这个目录）不在采集面内。
/// 变异 `use crate::observe::watcher as _;` 之后全量 211 passed。
///
/// 在一份通篇强调「跨两处的约束必须机检」的文件里，这条自己是注释。现在不是了。
#[test]
fn inbound_never_reaches_into_the_observe_layer() {
    // 人群 = 入方向整个目录（收行分派 · 规格 · 排空 · 门 · 登记处各功能）。
    let src: String = guard_core::addr::backend_inbound_sources()
        .into_iter()
        .map(|(_, prod)| prod)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        src.len() > 3000,
        "只剥出 {} 字节生产段 —— 抽取坏了，本断言在空转",
        src.len()
    );
    let hits: Vec<&str> = src
        .lines()
        .map(str::trim)
        .filter(|l| l.contains("observe::"))
        .collect();
    assert!(
        hits.is_empty(),
        "入方向伸进了读面：{hits:?}\n\
             §1.1 的线是按**职责**画的：入方向是传输 + 控制，读面的事不归它。\n\
             依赖方向只许 `inbound → control`。"
    );
}

/// ★ **`id` 不许被解析**（`INVARIANTS §28` 的代码强制）。
///
/// `INVARIANTS §28`：登记表主键必须 opaque ＋ 稳定。今天 `running` 表的主键就是客户端给的
/// 不透明 `id`，天然合规 —— 本条防的是**后人「顺手」从 id 里抠信息**
/// （比如约定 `sid:xxx` 前缀然后 `strip_prefix`）。一旦那样，`id` 就不再不透明，
/// 客户端换个格式就崩，而且后端会开始依赖一个它无权定义的结构。
#[test]
fn the_request_id_is_never_parsed() {
    // 人群 = 入方向整个目录（同上一条）。
    let src: String = guard_core::addr::backend_inbound_sources()
        .into_iter()
        .map(|(_, prod)| prod)
        .collect::<Vec<_>>()
        .join("\n");
    let banned = [
        ".parse",
        ".split",
        ".strip_prefix",
        ".strip_suffix",
        ".starts_with",
        ".ends_with",
    ];
    let hits: Vec<String> = src
        .lines()
        .map(str::trim)
        .filter(|l| l.contains("id.") || l.contains("id_for_task.") || l.contains("id_sup."))
        .filter(|l| banned.iter().any(|b| l.contains(b)))
        .map(|l| l.to_string())
        .collect();
    assert!(
        hits.is_empty(),
        "有人在解析 `id`：{hits:?}\n\
             它是**客户端给的不透明串** —— backend 只许 clone / 比较 / 回显。\n\
             从里面抠信息 = 让后端依赖一个它无权定义的结构（INVARIANTS §28）。"
    );
}

/// ★ `hello.commands` 就是注册表的名字、按字母排、无重（[`super::command_names`]）。
///
/// 此前这里钉的是手抄的名单 `COMMANDS` 与注册表两向相等（那面镜子删了，名字只住注册表一处）。
/// 剩下要钉的：hello 真的读它（不是另起一份）、它有序（上线的能力集稳定可读，与镜子那时逐字节相同）、
/// 名字不重（`lookup` 取第一个，重复会让后一条静默失效）。
#[test]
fn hello_commands_are_the_registry_names_in_order() {
    let names = super::command_names();
    assert!(
        names.len() >= 4,
        "注册表只有 {} 条 —— 本断言在空转",
        names.len()
    );
    let mut sorted = names.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(names, sorted, "`command_names()` 不是去重后的字典序");
    let from_registry: std::collections::BTreeSet<&str> =
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
            .map(|s| s.name)
            .collect();
    assert_eq!(
        names
            .iter()
            .copied()
            .collect::<std::collections::BTreeSet<_>>(),
        from_registry
    );
    // hello 那一格读的就是它（进程入口 `stream/entry.rs` 拼握手帧那一处）。
    let main = guard_core::production_code(include_str!("../../../src/backend/stream/entry.rs"));
    guard_core::find_pinned(&main, "commands: inbound::command_names()")
        .expect("`stream/entry.rs` 的 hello 不再从 `inbound::command_names()` 取 `commands`");
}

/// ★ **进程入口接上了插件名单**：读名单的那一手、常驻起来时跑的那一段、`features-set` 认名字的运行时全集，都经登记处接在
/// `stream/entry.rs` 生产段里。少一处 ⇒ 名单里的插件在那一处不出现（全集只剩编进来的 · 写了 `start` 的不起 · 关它被当成认不得）。
#[test]
fn the_entry_wires_the_plugin_list_into_the_registry() {
    let main = guard_core::production_code(include_str!("../../../src/backend/stream/entry.rs"));
    for pin in [
        "inbound::registry::on_read_list(control::machines::plugins::read_list)",
        "inbound::registry::start_all(&own)",
        "all: inbound::registry::all,",
    ] {
        guard_core::find_pinned(&main, pin)
            .unwrap_or_else(|_| panic!("`stream/entry.rs` 生产段里没有 `{pin}`"));
    }
}

/// `registry/mod.rs`（生产段）里照 `kind` 那一形声明的模块名：`pub(super) mod X;` 是功能文件，私有的 `mod X;` 是插件绑定
/// （不登命令、不进 `FEATURES`）。两种只认 `registry/mod.rs` 这一处，不另抄清单。
fn registry_mods(mod_rs: &str, kind: &str) -> std::collections::BTreeSet<String> {
    guard_core::production_code(mod_rs)
        .lines()
        .filter_map(|l| {
            l.trim()
                .strip_prefix(kind)?
                .strip_suffix(';')
                .map(str::to_string)
        })
        .collect()
}

/// ★ **登记处 == 盘上的功能文件**：`registry/` 下除 `mod.rs` 与插件绑定（`registry/mod.rs` 里私有的 `mod X;`）的文件名集合 == `FEATURES` 的名字集合（两向，盘上现取）；
/// `FEATURES` 名字不重、内核全在可选前面；各功能的命令名两两不交；编进来的命令名字无重。
///
/// 为什么要它：一份功能文件放进 `registry/` 却没进 `FEATURES`，它的命令**一条都不会编进** `commands_in(FEATURES)`，
/// 而别的判据都只看编进去的那张表 —— 那几条命令会静默消失（发过去只回 `unknown_command`）。
/// 两侧异源：一侧是盘上的文件，一侧是编进去的 `FEATURES` 各行自报的名字。
#[test]
fn the_registry_files_are_exactly_the_features() {
    let sources = guard_core::addr::backend_inbound_sources();
    let all: Vec<(String, &String)> = sources
        .iter()
        .filter_map(|(rel, src)| {
            rel.strip_prefix("src/backend/stream/inbound/registry/")
                .map(|f| (f.trim_end_matches(".rs").to_string(), src))
        })
        .filter(|(f, _)| f != "mod")
        .collect();
    // 盘上每一份都在 `registry/mod.rs` 里声明成功能文件或插件绑定；只拿功能文件往下比。
    let mod_rs = sources
        .iter()
        .find(|(rel, _)| rel == "src/backend/stream/inbound/registry/mod.rs")
        .map(|(_, src)| src.as_str())
        .expect("`registry/mod.rs` 不在扫描的源码里");
    let features_declared = registry_mods(mod_rs, "pub(super) mod ");
    let bindings = registry_mods(mod_rs, "mod ");
    for (f, _) in &all {
        assert!(
            features_declared.contains(f) || bindings.contains(f),
            "`registry/{f}.rs` 在 `registry/mod.rs` 里既不是 `pub(super) mod`（功能文件）也不是私有 `mod`（插件绑定）"
        );
    }
    let entries: Vec<(String, &String)> = all
        .into_iter()
        .filter(|(f, _)| features_declared.contains(f))
        .collect();
    // 每一份自报的名字 == 它自己的文件名（两份互换名字时集合仍相等，这一条才拦得住）。
    for (stem, src) in &entries {
        if let Err(why) = guard_core::find_pinned(src, &format!("name: \"{stem}\",")) {
            panic!("`registry/{stem}.rs` 的 `FEATURE.name` 不是它自己的文件名：{why}");
        }
    }
    let on_disk: std::collections::BTreeSet<String> = entries.into_iter().map(|(f, _)| f).collect();
    let features = super::registry::FEATURES;
    let listed: Vec<&str> = features.iter().map(|f| f.name).collect();
    // 名字不重；先后只钉一条：内核全在可选前面（可选插件 `needs` 的都在它前头，汇总照这个先后）。
    // 哪几个功能不在这里逐个写死 —— 盘上文件与表两向相等（下面）已经管住，加一个插件不用来改这一条。
    let distinct: std::collections::BTreeSet<&str> = listed.iter().copied().collect();
    assert_eq!(
        distinct.len(),
        listed.len(),
        "`FEATURES` 里有重名：{listed:?}"
    );
    let first_optional = features
        .iter()
        .position(|f| f.tier == crate::wire::spec::Tier::Optional)
        .unwrap_or(features.len());
    assert!(
        features[first_optional..]
            .iter()
            .all(|f| f.tier == crate::wire::spec::Tier::Optional),
        "`FEATURES` 里内核排在了可选后面：{listed:?}"
    );
    let in_table: std::collections::BTreeSet<String> =
        listed.iter().map(|n| n.to_string()).collect();
    assert_eq!(
        on_disk,
        in_table,
        "\n`registry/` 下的文件与 `FEATURES` 列的功能对不上。\n  \
         盘上有、表里没有（🔴 **那个功能的命令一条都没编进去**）：{:?}\n  \
         表里有、盘上没有：{:?}",
        on_disk.difference(&in_table).collect::<Vec<_>>(),
        in_table.difference(&on_disk).collect::<Vec<_>>()
    );
    // 各功能两两不交，编进来的命令名字无重。
    let mut seen: std::collections::BTreeMap<&str, &str> = Default::default();
    for feature in features {
        for spec in feature.commands {
            if let Some(other) = seen.insert(spec.name, feature.name) {
                panic!(
                    "`{}` 同时登记在 `{other}` 与 `{}` —— 同一个名字只许落一个功能",
                    spec.name, feature.name
                );
            }
        }
    }
    let names: std::collections::BTreeSet<&str> =
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
            .map(|s| s.name)
            .collect();
    assert_eq!(
        names.len(),
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
            .count(),
        "`commands_in(FEATURES)` 里有重名命令"
    );
}

/// ★★ **`files-read` 上线的那一组 == 它的 `Ask` 声明的那一组**，而且每一条真够得到入口、只回自己登记的码。
///
/// 两张表：读族每条 `Ask` 的 `CAPABILITY`（`files::tests::CAPABILITIES` 从它们现取）与命令表 `commands_in(FEATURES)`。
/// 两张之间没有判据 = 「上线少接一条」「表里有、分派没有」都静默（`p1t-removal-cause` 那次真 bug 的形状）。
#[test]
fn the_files_read_family_is_online_exactly_as_it_is_declared() {
    // ④ 那一步真调每一条读能力：`files-index-rebuild` 不给 `path` 就重走家目录、装上常驻那一份 ⇒ 拿那把唯一的锁
    //   （不拿 ⇒ 与 `files::index` 那几条「清空了再查」并发时把状态换掉，CI 上并行跑时现红过）。
    let _lock = crate::files::index::test_support::resident_lock();
    // ① 名字：能力名把 `.` 换成 `-` 就是线上名（反向那一半住 `files::answer_wire`）。
    let declared: std::collections::BTreeSet<String> = crate::files::test_support::CAPABILITIES
        .iter()
        .map(|n| n.replace('.', "-"))
        .collect();
    assert!(
        declared.len() >= 4,
        "读族只声明了 {} 条 —— 本条在空转",
        declared.len()
    );
    // 反向替换够用的前提：能力名里**没有** `-`。它一旦被破坏，`answer_wire` 会静默地
    // 去查一个不存在的能力名，而上面那个映射照样对得上。
    for n in crate::files::test_support::CAPABILITIES {
        assert!(
            !n.contains('-'),
            "能力名 `{n}` 里有 `-` —— `files::answer_wire` 的反向替换从此会翻错，\n\
             而名字集合那一半照样绿。要么换能力名，要么把翻译改成一张显式的表。"
        );
    }
    // 🔴 `files-` 这个线上前缀底下**从此有两族**，而它们**互不相交**：
    //   读那一族的住址是 `files::Ask`（`src/backend/files/`，整族纯读），
    //   写那一面是 `commands_in(FEATURES)` 上拿写句柄（`run.face`）的那几条（`control/`，会改变世界）。
    //   ⇒ 本条的人群必须**先把写那一面减掉**，否则它会把写那一面当成「读族漏声明了一条」
    //   （现打：不减的话逐字报 `files-create` 在 wired 里而不在 declared 里）。
    //   ⚠ 减法按命令表上的档位取，不是按名字手写一份 —— 手写第二份就是下一个漂移源。
    // 写那一族里不拿写句柄、不经写面那一扇的：撤一组复制 · 删除 · 改权限（`files/batch.rs`，只立旗、不碰盘）·
    // 归档 · 取消归档（`files_session_face.rs`，跑那一家自己的命令、不碰盘）·
    // 本机后端代窗口跑一组 · 存大文本与拉图（`control/files/batch_run.rs` · `text_relay.rs`，经门问那台、自己不拿写句柄）。
    let off_face = [
        <crate::faces::files::files_write_face::FilesBatchStop as crate::wire::typed::Command>::NAME,
        <crate::faces::files::files_session_face::FilesArchiveSession as crate::wire::typed::Command>::NAME,
        <crate::faces::files::files_session_face::FilesUnarchiveSession as crate::wire::typed::Command>::NAME,
        <crate::control::files::batch_run::FilesBatchRun as crate::wire::typed::Command>::NAME,
        <crate::control::files::batch_run::FilesBatchAnswer as crate::wire::typed::Command>::NAME,
        <crate::control::files::text_relay::FilesTextPart as crate::wire::typed::Command>::NAME,
        <crate::control::files::text_relay::FilesTextSave as crate::wire::typed::Command>::NAME,
        <crate::control::files::text_relay::FilesPull as crate::wire::typed::Command>::NAME,
        <crate::control::files::text_relay::FilesPullPart as crate::wire::typed::Command>::NAME,
    ];
    let write_face: std::collections::BTreeSet<String> =
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
            .filter(|s| s.run.face)
            .map(|s| s.name)
            .chain(off_face)
            .map(str::to_string)
            .collect();
    assert!(
        write_face.len() >= 10,
        "拿写句柄的命令只有 {} 条 —— 下面那个减法差不多退化成恒等，本条的分家没在钉任何东西",
        write_face.len()
    );
    // 两族**不许有交集**：同一个线上名要是两边都声明，`commands_in(FEATURES)` 上那一条
    // 到底调哪一族就成了「谁先被 match 到」，而那不是契约。
    let overlap: Vec<&String> = write_face.intersection(&declared).collect();
    assert!(
        overlap.is_empty(),
        "这几个线上名同时被读族与写面声明了：{overlap:?}\n\
         ⇒ 那一条命令调哪一族取决于分派的书写顺序，而不是声明 —— 必须改掉其中一侧的名字。"
    );
    let all_files_prefixed: std::collections::BTreeSet<String> =
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
            .map(|s| s.name)
            .filter(|n| n.starts_with("files-"))
            .map(str::to_string)
            .collect();
    let wired: std::collections::BTreeSet<String> = all_files_prefixed
        .difference(&write_face)
        .cloned()
        .collect();
    assert_eq!(
        wired, declared,
        "\n`files-read` 上线的那一组与读族 `Ask` 声明的那一组对不上。\n\
         少接一条的后果是静默的：能力在、判据在，而调用方发过去只会拿到 `unknown_command`。"
    );
    // ★ 写那一面的每条命令：喂空 `args` 落在它登记的码上（码表从错误枚举来）。
    for name in &write_face {
        let spec = crate::stream::inbound::registry::commands_in(
            crate::stream::inbound::registry::FEATURES,
        )
        .find(|s| s.name == name)
        .unwrap_or_else(|| panic!("`{name}` 不在编进来的命令里"));
        // 真的调一次：喂空 `args` ⇒ 落在这条命令登记的码上（不经写面那一扇的那几条不在这里调）。
        if off_face.contains(&name.as_str()) {
            continue;
        }
        if let Err(e) = crate::stream::inbound::write_tests::ask(name, &serde_json::json!({})) {
            let code = cmd_wire::failed::Failed::code_or_fallback(e.code.clone());
            assert!(
                spec.codes.contains(&code.as_str()),
                "`{name}` 回了一个它没登记的 code `{code}`（{}）",
                e.said
            );
        }
    }

    // ② ③ 逐条：读的那几条都在登记表上。
    let mut checked = 0usize;
    for cap in crate::files::test_support::CAPABILITIES {
        let online = cap.replace('.', "-");
        let spec = crate::stream::inbound::registry::commands_in(
            crate::stream::inbound::registry::FEATURES,
        )
        .find(|s| s.name == online)
        .unwrap_or_else(|| panic!("`{online}` 不在编进来的命令里 —— 上面那条应该先红"));
        checked += 1;

        // ④ 真的调一次：喂空 `args` ⇒ 要么成功，要么落在这条命令登记的码上；落到 `unknown_capability` 就说明能力接错了。
        let out = crate::files::test_support::answer_wire(
            &online,
            &serde_json::json!({}),
            &Default::default(),
        );
        if let Err(s) = out {
            let (code, msg) = (
                cmd_wire::failed::Failed::code_or_fallback(s.code.clone()),
                s.said,
            );
            assert_ne!(
                code, "unknown_capability",
                "`{online}` 够不到任何能力（{msg}）"
            );
            assert!(
                spec.codes.contains(&code.as_str()),
                "`{online}` 回了一个它没登记的 code `{code}`（{msg}）"
            );
        }
    }
    assert_eq!(
        checked,
        crate::files::test_support::CAPABILITIES.len(),
        "只逐条判过 {checked} 条 —— 本条在空转"
    );
}

/// 帧命令名与它们派生出来的 CLI 面里零个带宿主名 `tmux` 的（名字按「终端」叫，宿主只是实现）。
/// 人群从 `commands_in(FEATURES)` 现取；正控：同一个找法在子命令全集里认得出手写的 `--tmux-notify`（tmux 钩子入口，不由帧命令派生）。
#[test]
fn no_frame_command_or_derived_cli_flag_names_the_tmux_host() {
    let names_tmux = |s: &str| s.split(['-', '_']).any(|w| w == "tmux");
    let frame: Vec<&str> =
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
            .map(|s| s.name)
            .filter(|n| names_tmux(n))
            .collect();
    let derived: Vec<String> =
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
            .filter(|s| crate::stream::cli::cli_exposed(s))
            .map(|s| crate::stream::cli::flag_of(s.name))
            .filter(|f| names_tmux(f))
            .collect();
    assert!(
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
            .count()
            > 50,
        "只取到 {} 条帧命令 —— 人群塌了",
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
            .count()
    );
    assert_eq!(frame, Vec::<&str>::new(), "帧命令名里带了宿主名 tmux");
    assert_eq!(
        derived,
        Vec::<String>::new(),
        "派生出来的 CLI 面带了宿主名 tmux"
    );
    assert!(
        crate::stream::cli::tests::subcommands()
            .iter()
            .any(|f| names_tmux(f)),
        "正控失败：同一个找法在子命令全集里认不出 `--tmux-notify` —— 上面的零命中不可信"
    );
}

/// ★ **收了、校验了、然后丢掉** 的入参：`xxx_arg(args, "名", …)?;` 整句丢弃返回值（或 `let _ = xxx_arg(…)`）。
///
/// 那一格在注册表的字段表里写着、在协议文档里写着，调用方照着它画按钮 —— 而处理函数只验了它的形状、从不读它的值。
/// `terminal-input` 的 `take` 就是这样活了几个月（第二个前端画了一颗「接管输入」，按下去什么都不变）。
/// 要它真不起作用就删掉它（字段表 · 校验 · 调用方 · 文档一起），别留一个只校验不用的格。
#[test]
fn no_handler_validates_an_arg_and_then_throws_it_away() {
    // 扫 `src/backend`（本条住 `tests/backend/`，不在自己的语料里 —— 靠住址，见 `scan_tree!` 头注）。
    let root = guard_core::addr::backend_src_root();
    let files = guard_core::scan_tree!(&root, &["rs"]);
    assert!(
        files.len() > 50,
        "只扫到 {} 份 .rs —— 走错树了，本条在空转",
        files.len()
    );
    // 一句话的形状：可选的 `let _ =`，然后 `<名字>_arg(`，以 `)?;` 收尾（单行）。
    let discarded = |line: &str| -> bool {
        let t = line.trim();
        let t = t.strip_prefix("let _ =").map(str::trim_start).unwrap_or(t);
        let Some(open) = t.find('(') else {
            return false;
        };
        let head = &t[..open];
        // 整句就是这一次调用：调用者是一条路径（`a::b_arg`），前面没有 `let x =` 之类接住它。
        let callee = head.rsplit("::").next().unwrap_or(head);
        !callee.is_empty()
            && callee.ends_with("_arg")
            && head
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == ':')
            && t[open..].contains('"')
            && (t.ends_with(")?;") || (line.trim().starts_with("let _ =") && t.ends_with(");")))
    };
    let mut hits = Vec::new();
    let mut seen_calls = 0usize;
    for (f, raw) in &files {
        let prod = guard_core::addr::production_side_of(f, raw);
        for line in prod.lines() {
            seen_calls += line.matches("_arg(").count();
            if discarded(line) {
                hits.push(format!("{}: {}", f.display(), line.trim()));
            }
        }
    }
    assert!(
        seen_calls > 10,
        "生产段里 `_arg(` 一共才 {seen_calls} 处 —— 量具坏了，本条在空转"
    );
    assert!(
        hits.is_empty(),
        "这些入参验完就丢了（返回值没人用）：\n{}\n要么真用它，要么把这一格从字段表 · 校验 · 调用方 · 协议文档里一起删掉。",
        hits.join("\n")
    );
}

/// ★ **登记处文件只放登记行**：`registry/` 下的功能文件（`registry/mod.rs` 里 `pub(super) mod X;` 那几份）生产段没有 `impl … Command for`。
/// 命令本体（标记类型 ＋ `Command` · `Handle`）住它那一功能包（faces · control …），登记处文件只写「这条命令登记在这个功能、哪一档、一句话」。
/// 插件绑定（私有 `mod X;`）不是功能文件：独立进程插件命令那一形住绑定自己，不归哪个功能。
#[test]
fn registry_families_hold_only_registration_lines() {
    let sources = guard_core::addr::backend_inbound_sources();
    let mod_rs = sources
        .iter()
        .find(|(rel, _)| rel == "src/backend/stream/inbound/registry/mod.rs")
        .map(|(_, src)| src.as_str())
        .expect("`registry/mod.rs` 不在扫描的源码里");
    let features = registry_mods(mod_rs, "pub(super) mod ");
    let families: Vec<&(String, String)> = sources
        .iter()
        .filter(|(rel, _)| {
            rel.strip_prefix("src/backend/stream/inbound/registry/")
                .and_then(|f| f.strip_suffix(".rs"))
                .is_some_and(|f| features.contains(f))
        })
        .collect();
    assert!(
        families.len() >= 5,
        "只找到 {} 份登记处文件 —— 抽取坏了，本条在空转",
        families.len()
    );
    let hits: Vec<String> = families
        .iter()
        .flat_map(|(rel, prod)| {
            prod.lines()
                .map(str::trim)
                .filter(|l| l.starts_with("impl") && l.contains("Command for"))
                .map(move |l| format!("{rel}: {l}"))
        })
        .collect();
    assert!(
        hits.is_empty(),
        "登记处文件里住着命令本体：{hits:?}\n标记类型与 `impl Command` · `impl Handle` 挪进它那一功能包，登记处文件只留登记行。"
    );
}

/// ★ **一条命令的登记只住登记行**：入方向与 CLI 面没有「命令名 → 某一格」另记的表。
/// 期限上限（`.capped`）· 成品住处（`.places`）· 上不上 CLI 面（`.stream_only` · `.ui_only`）都写在那条命令的登记行上，
/// 枢纽问得到的那几条住资产域（`assets::hub_inner::NAMES`）。按名另记一张，加一条命令就得记得回来改它。
#[test]
fn no_table_keyed_by_command_name_besides_the_registry() {
    const VIEWS: &str = include_str!("../../../src/backend/stream/inbound/views.rs");
    const DOORS: &str = include_str!("../../../src/backend/stream/inbound/doors.rs");
    const CAPS: &str = include_str!("../../../src/backend/stream/inbound/caps.rs");
    const CLI: &str = include_str!("../../../src/backend/stream/cli.rs");
    let pins: &[(&str, &str, &str)] = &[
        (
            "src/backend/stream/inbound/views.rs",
            VIEWS,
            "const PLACES:",
        ),
        (
            "src/backend/stream/inbound/doors.rs",
            DOORS,
            "const HUB_INNER:",
        ),
        ("src/backend/stream/inbound/caps.rs", CAPS, "const CAPS:"),
        ("src/backend/stream/cli.rs", CLI, "const STREAM_ONLY:"),
        ("src/backend/stream/cli.rs", CLI, "const UI_ONLY:"),
    ];
    let hits: Vec<String> = pins
        .iter()
        .filter(|(_, src, decl)| guard_core::production_code(src).contains(decl))
        .map(|(rel, _, decl)| format!("{rel}: {decl}"))
        .collect();
    assert!(
        hits.is_empty(),
        "按命令名另记的表还在：{hits:?}\n那一格写到命令的登记行上（`CommandSpec` 的 const fn），表删掉。"
    );
}

/// ★ **分派臂不写功能包的事**：`inbound/mod.rs` 生产段不自己造推送帧的体（`Changed::…` 那一格的成品归它那一功能包，
/// 比如 login 收尾推的 `changed {login}` 在 `faces::accounts::login_face::start` 里造）。分派只认命令、交通道。
#[test]
fn the_dispatch_does_not_build_feature_frames() {
    let prod =
        guard_core::production_code(include_str!("../../../src/backend/stream/inbound/mod.rs"));
    assert!(
        prod.len() > 3000,
        "只剥出 {} 字节生产段 —— 抽取坏了",
        prod.len()
    );
    let hits: Vec<&str> = ["Changed::", "FilesBatch {"]
        .into_iter()
        .filter(|needle| prod.contains(needle))
        .collect();
    assert!(
        hits.is_empty(),
        "`inbound/mod.rs` 自己造了 {hits:?}：挪回那一功能包（它收应答通道、自己造那一帧）"
    );
}
