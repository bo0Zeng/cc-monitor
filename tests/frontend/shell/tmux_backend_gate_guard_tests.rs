use std::fs;

/// 远端 tmux 命令里**只读**的动词。不在这张表里的一律按「有破坏性」处理。
///
/// ⚠ **默认拒绝是本条的全部要点**：加一个新动词（`respawn-pane` / `kill-pane` /
/// `paste-buffer` / `set-option` …）不需要谁想起来把它登记成危险的 ——
/// 它天然就落在网里，除非有人**明确**把它写进这张只读表并为此负责。
const READ_ONLY_VERBS: &[&str] = &[
    "ls",
    "list-sessions",
    "list-windows",
    "capture-pane",
    "display-message",
    "show-option",
    "has-session",
];

/// 走 Gate 的唯一入口（Gate 2 远端半支与被守护的命令拼成**一条原子命令**）。
const GATE_BUILDER: &str = "build_guarded_tmux_cmd";

/// 取 `at` 所在的那个**顶层函数**（名字，函数体）。
fn enclosing_fn(src: &str, at: usize) -> (String, String) {
    let head = &src[..at];
    let start = [
        head.rfind("\nfn "),
        head.rfind("\npub fn "),
        head.rfind("\npub async fn "),
        head.rfind("\nasync fn "),
        head.rfind("\npub(crate) fn "),
    ]
    .into_iter()
    .flatten()
    .max()
    .unwrap_or(0);
    let rest = &src[start..];
    let end = rest.find("\n}\n").map(|k| k + 3).unwrap_or(rest.len());
    let body = rest[..end].to_string();
    let name = body
        .split_once("fn ")
        .map(|(_, t)| {
            t.chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect::<String>()
        })
        .unwrap_or_default();
    (name, body)
}

/// ★ **正题（新增）**：monitor 侧发出的每一条远端 tmux 命令，
/// 要么动词是只读的，要么它所在的函数**走 Gate**。
///
/// # 它补的是哪个洞
///
/// 本模块原来只看住**两个写死的签名**（`GUARDED_COMMANDS`，随那两条命令迁到界面一起删了）。
/// 实测：往 `tmux.rs` 追加一条
/// `pub async fn tmux_respawn_pane(..)`，里面直接 `format!("tmux respawn-pane -k -t {..}")`
/// 再经当时的远端 exec 原语发出去 ——**`respawn-pane -k` 会杀掉 pane 里正在跑的进程**，
/// 是彻头彻尾的破坏性操作，而且**完全不经 §34 的任何一道 Gate**。
/// 全量 `cargo test --workspace`：**985 条全绿，一条都没响。**
///
/// ⇒ 病根还是那一个：**用手写清单描述人群**。看住的是「今天这两个函数」，
/// 不是「所有会对远端下命令的地方」。加第三个就出圈，而且没有任何信号。
///
/// # 人群与判准（先量后定，量到的都写在这）
///
/// 人群 = monitor 生产段里每一处 `tmux <动词>` 字符串（整棵生产段，不是一份文件）。
///
/// # ★★ 判准只有一条，没有「或」
///
/// monitor 侧没有会拼破坏性 tmux 命令的路（送键与杀会话只走后端）。
/// 「动词只读 **或**所在函数含 `build_guarded_tmux_cmd`」这种判准里，右半是空的或分支，**留着是危险的**：
/// 它给「重新长出一个受托者、然后把破坏性动词挂上去」留着一条合法路。
/// ⇒ 判准是：**monitor 侧发出的每一条远端 tmux 命令都必须是只读动词**（[`READ_ONLY_VERBS`]），
/// 「走 Gate 的破坏性动词」一个都不允许。
///
/// ⚠ **人群里仍可能混进错误消息串**（`format!("tmux …: {..}")` 这种）。
/// 刻意不去区分「命令串」与「消息串」—— 文本上分不干净。⚠ 但**代价随判准收紧变了**：
/// 多算一处含破坏性动词的**消息串**
/// 就是一次**误红**。⇒ 现打：monitor 生产段里这样的消息串**零处**
/// （那两处 `tmux kill-session: {..}` / `tmux send-keys: {..}` 随回落一起走了）。
/// 哪天又长出来，正确处置是把那句消息改得不含裸动词，**不是**把动词塞进只读表。
/// `tmux ` 之后的动词：先跳过插值占位（`{UTF8_CLIENT_FLAG}`）与 `-x` 形状的全局旗标。
///
/// 原来只看紧跟 `tmux ` 的小写字母 ⇒ 真正发出去的那条
/// `tmux {UTF8_CLIENT_FLAG} ls -F …` 一直读成空动词、**被跳过**；本条的地板 1 其实是一句报错消息
/// （`CCM_TMUX_UNPARSABLE … tmux ls …`）撑着的。那句消息抽进文案表以后人群归零、地板红了，
/// 才看见这个洞：`tmux {旗标} respawn-pane` 这种形状同样会被跳过。⇒ 改成跳过占位与旗标再读动词，
/// 人群回到真命令本身。
fn verb_after_tmux(rest: &str) -> String {
    let mut s = rest;
    loop {
        s = s.trim_start_matches(' ');
        if s.starts_with('{') {
            match s.find('}') {
                Some(k) => s = &s[k + 1..],
                None => return String::new(),
            }
        } else if s.starts_with('-') {
            s = s.trim_start_matches(|c: char| !c.is_whitespace());
        } else {
            break;
        }
    }
    s.chars()
        .take_while(|c| c.is_ascii_lowercase() || *c == '-')
        .collect()
}

#[test]
fn verb_after_tmux_skips_placeholders_and_global_flags() {
    assert_eq!(verb_after_tmux("{UTF8_CLIENT_FLAG} ls -F x"), "ls");
    assert_eq!(verb_after_tmux("-u respawn-pane -k"), "respawn-pane");
    assert_eq!(verb_after_tmux("kill-session -t x"), "kill-session");
    assert_eq!(verb_after_tmux(">/dev/null"), "");
}

#[test]
fn every_remote_tmux_verb_is_either_read_only_or_routed_through_the_gate() {
    // 人群是整棵 monitor 生产段。
    let (_, prod) = monitor_production_corpus();
    // ★ 受托者不许出现。这一句就是「那个空的或分支」的回潮闸 ——
    //   有人重新拼一个 `build_guarded_tmux_cmd` 出来，本条当场红。
    assert!(
        !prod.contains(GATE_BUILDER),
        "monitor 生产段里又出现了 `{GATE_BUILDER}` —— 那是 monitor 自己拼\n\
             「原子 verify+act 远端 shell 串」的受托者；kill / send-keys 只走后端，\n\
             没有一次性 SSH 回落。要恢复它先重新裁定。"
    );
    let (seen_read_only, bad) = scan_verbs(&prod);
    // 人群归零：`list_remote_tmux` 改问那台后端的 `tmux-list`，monitor 侧**零处**远端 tmux 命令串。
    //   不把地板改成 0 了事，而是**人群恒等 0 ＋ 一份合成坏语料承重**（正控，扫描器认得出违规）。
    assert_eq!(
        seen_read_only, 0,
        "monitor 侧又长出了远端 tmux 只读命令串 —— 列会话今天问那台后端 `tmux-list`"
    );
    let (_, caught) =
        scan_verbs("fn synthetic() { let c = format!(\"tmux {x} kill-session -t =a:\"); }");
    assert_eq!(
        caught.len(),
        1,
        "正控：扫描器认不出合成语料里那条改状态的 tmux 命令 —— 本条空转"
    );
    assert!(
        bad.is_empty(),
        "monitor 侧有**不是只读动词**的远端 tmux 命令：\n{}\n\
             monitor 只许对远端 tmux 下**只读**命令 —— 改状态的一律走后端\n\
             （`C5` 逐字：任何改状态的 tmux 命令一律归 `control/`）。\n\
             ⚠ **别把动词加进 `READ_ONLY_VERBS` 来消红** —— 那张表只收真正不改变远端状态的动词。\n\
             正确动作：把这条命令搬进后端的 `control/`，让它过 `admit` / `admit_destructive`。",
        bad.join("\n")
    );
}

/// 把「数远端 tmux 动词」那一段抽成函数：真生产段与合成正控语料共用同一把尺子。
fn scan_verbs(prod: &str) -> (usize, Vec<String>) {
    let mut seen_read_only = 0usize;
    let mut bad: Vec<String> = Vec::new();
    let mut from = 0usize;
    while let Some(rel) = prod[from..].find("tmux ") {
        let i = from + rel;
        from = i + "tmux ".len();
        let verb = verb_after_tmux(&prod[from..]);
        if verb.is_empty() {
            continue;
        }
        let (fname, _) = enclosing_fn(&prod, i);
        if READ_ONLY_VERBS.contains(&verb.as_str()) {
            seen_read_only += 1;
        } else {
            bad.push(format!("  {fname}() 里的 `tmux {verb}`"));
        }
    }
    // 抽取器自检：一处都没数到 ⇒ 剥生产段或扫描坏了，本条此刻量不到东西。
    // 🔴 人群归零之后本条就是空真（`bad` 恒空）—— 该做的不是把地板改成 0，
    //    是给它一份**会漂的活体语料**（同本文件 `every_target_placeholder_comes_from_exact_target`
    //    的做法：人群 0 + 一份合成坏语料承重）。
    (seen_read_only, bad)
}

/// monitor 生产段（剥 `#[cfg(test)]` 与注释行）里的全部 `.rs`，拼成一份语料。
fn monitor_production_corpus() -> (usize, String) {
    let root = guard_core::addr::repo_root().join("src/frontend/shell/src");
    let mut corpus = String::new();
    let mut files = 0usize;
    for (_, one_file) in guard_core::scan_tree_excluding(&root, &["rs"], &[]) {
        files += 1;
        corpus.push_str(&guard_core::strip_comment_lines(
            &guard_core::production_code(&one_file),
        ));
        corpus.push('\n');
    }
    (files, corpus)
}

/// ★★**monitor 里没有杀会话的第二条路**（零命中 ＋ 正控）。
///
/// 守的要求：`INVARIANTS §34`（破坏性动作过三道门，门只住后端 `control/sessions/terminals/gate.rs`）与定框 `C5`
/// 「任何改状态的 tmux 命令一律归 `control/`」—— 杀会话今天只剩一条路：界面 · 手机经通道说后端的 `terminal-end`，
/// 后端先 `admit_destructive` 拿**句柄**再杀。monitor 里再长出一处自己拼 `kill-session` 的 shell 串，
/// 就是对**名字**下手的回落回来了（TOCTOU 窗口）。
/// 正控：同一识别器在后端 `control/sessions/terminals/kill.rs` 的生产段上认得出那个动词。
#[test]
fn the_monitor_has_no_second_path_that_kills_a_session() {
    let (files, corpus) = monitor_production_corpus();
    assert!(files > 100, "只扫到 {files} 份 monitor 源码 —— 遍历坏了");
    let verb = ["kill", "session"].join("-");
    assert!(
        !guard_core::contains_word(&corpus, &verb),
        "monitor 生产段里又出现了 `{verb}` —— 杀会话在 monitor 里长回了一条自己拼 shell 串的路。\n\
         杀会话只许走后端的 `terminal-end`（先过身份门 ＋ 窗口门、对句柄下手）；界面经 `src/frontend/ui/features/sessions/terminals/terminal-reads.ts::endTerminals` 交本机后端 `terminals-end`，各台照 `terminal-end` 的本体做。"
    );
    let kill_rs = guard_core::production_code(
        &fs::read_to_string(
            guard_core::addr::backend_src_root().join("control/sessions/terminals/kill.rs"),
        )
        .expect("读后端 control/sessions/terminals/kill.rs"),
    );
    assert!(
        guard_core::contains_word(&kill_rs, &verb),
        "正控失败：后端 `control/sessions/terminals/kill.rs` 的生产段里认不出 `{verb}` —— 识别器瞎了，上面那个零命中不可信"
    );
}

/// ★★**界面说结束只经一处**：`terminals-end` 的 `callTyped` 只住 `src/frontend/ui/features/sessions/terminals/terminal-reads.ts`（交本机后端，它按台分组、合那一句）；
/// 界面直接问某台的 `terminal-end`、以及 `launch` · `kill` 两条 ⇒ 全界面零处。
///
/// 守的要求：「业务解释只有一个家」—— 结束被拒怎么说、几台的结局怎么合，只在后端那一份里；
/// 别处直接 `callTyped(…, "terminals-end", …)` 就是第二条路，界面逐台问 `terminal-end` 就是界面自己当信差、自己合句。
/// 两向相等：出现这个字面量的文件集合 == `{terminal-reads.ts}`；正控：那一份里恰好一处。
#[test]
fn the_front_end_ends_terminals_only_through_one_module() {
    let root = guard_core::addr::repo_root();
    let mut homes: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    let mut scanned = 0usize;
    let needles = ["callTyped(LOCAL, \"terminals-end\""];
    let gone = [
        "chan.call(origin, \"launch\"",
        "callTyped(origin, \"kill\"",
        "callTyped(origin, \"terminal-end\"",
        "callTyped(LOCAL, \"terminal-end\"",
    ];
    let mut gone_hits: Vec<String> = Vec::new();
    let mut counts: std::collections::BTreeMap<&str, usize> = Default::default();
    for (p, text) in guard_core::scan_tree_excluding(&root.join("src"), &["ts"], &[]) {
        let rel = p
            .strip_prefix(&root)
            .unwrap_or(&p)
            .to_string_lossy()
            .replace('\\', "/");
        scanned += 1;
        let prod = guard_core::strip_comment_lines(&text);
        if gone.iter().any(|g| prod.contains(g)) {
            gone_hits.push(rel.clone());
        }
        for n in needles {
            let c = prod.matches(n).count();
            if c > 0 {
                homes.entry(n.to_string()).or_default().push(rel.clone());
                if rel == "src/frontend/ui/features/sessions/terminals/terminal-reads.ts" {
                    *counts.entry(n).or_default() += c;
                }
            }
        }
    }
    assert!(scanned > 100, "只扫到 {scanned} 份前端源码 —— 遍历坏了");
    for n in needles {
        assert_eq!(
            homes.get(n).cloned().unwrap_or_default(),
            vec!["src/frontend/ui/features/sessions/terminals/terminal-reads.ts".to_string()],
            "`{n}` 出现在 `src/frontend/ui/features/sessions/terminals/terminal-reads.ts` 之外（或那一份里没有了）—— 界面说结束的家不止一个"
        );
    }
    assert!(
        gone_hits.is_empty(),
        "界面又发起了 `launch` / `kill`，或逐台问 `terminal-end`：{gone_hits:?}"
    );
    // 正控 ＋ 恒等：结束 1。
    assert_eq!(
        counts.into_iter().collect::<Vec<_>>(),
        vec![("callTyped(LOCAL, \"terminals-end\"", 1)],
        "`src/frontend/ui/features/sessions/terminals/terminal-reads.ts` 里这一条的处数变了 —— 多一处是长出了第二个调用点，少一处是那条路没了"
    );
}

/// ★★**monitor 里抓屏一条路都不剩**（零命中 ＋ 正控）。
///
/// 守的要求：「迁到通道之后，业务解释是不是**只有一个家**」——
/// 抓屏的解释只住 `src/frontend/ui/features/sessions/terminals/terminal-reads.ts`（`terminal-preview`）；monitor 里再长出一条拼 shell 串抓屏的路，就是同一件事的第二份实现。
/// 正控：同一份语料里认得出 monitor 那个唯一的起子进程口（原来认的是 `tmux.rs` 的转调壳，那份文件删了）。
#[test]
fn the_monitor_has_no_capture_path_any_more() {
    let (files, corpus) = monitor_production_corpus();
    assert!(files > 100, "只扫到 {files} 份 monitor 源码 —— 遍历坏了");
    // 形态现拼，免得本文件自己被别的扫描收进人群。
    let shapes = [
        format!("tmux {}", ["capture", "pane"].join("-")),
        ["NO", "PANE"].join("_"),
        ["capture", "via", "backend"].join("_"),
    ];
    for shape in &shapes {
        assert!(
            !corpus.contains(shape.as_str()),
            "monitor 生产段里又出现了 `{shape}` —— 抓屏在 monitor 里长回了一条路；\
             它只许住界面一处（`src/frontend/ui/features/sessions/terminals/terminal-reads.ts::previewShot`）"
        );
    }
    assert!(
        guard_core::contains_word(&corpus, "ConsolePolicy"),
        "正控失败：同一份语料里认不出 `spawn_managed` 的 `ConsolePolicy` —— 上面的零命中不可信"
    );
}

/// ★ **monitor 里没有一处把目标插进 tmux 命令串**（`-t {…}`，零命中 ＋ 合成语料两向承重）。
///
/// 裸 `-t <名>` 是「精确 → 名字开头 → glob」三级解析（`INVARIANTS §31a`，tmux 3.6 实测：只有 `sib-2` 时 `kill-session -t sib` 杀掉 `sib-2`）。
/// 精确匹配形 `=名:` 只住后端 `common/tmux_utf8.rs::exact_target`；monitor 这一侧连那份跨轨锚点也删了 ⇒ 人群恒等 0，
/// 牙压在两份合成语料上（同一把尺子在坏语料上红、在调了 `exact_target` 的语料上不红）。
#[test]
fn every_target_placeholder_comes_from_exact_target() {
    fn bad_of(src: &str) -> Vec<String> {
        let lines: Vec<&str> = src.lines().collect();
        let mut out = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            if !line.contains("-t {") {
                continue;
            }
            let mut s = i;
            while s > 0 && !lines[s].contains("fn ") {
                s -= 1;
            }
            let name: String = lines[s]
                .split(" fn ")
                .nth(1)
                .or_else(|| lines[s].strip_prefix("fn "))
                .unwrap_or("")
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            let body: String = lines[s..=i].join("\n");
            if !body.contains("exact_target(") {
                out.push(name);
            }
        }
        out
    }
    let (_, corpus) = monitor_production_corpus();
    assert_eq!(
        bad_of(&corpus),
        Vec::<String>::new(),
        "monitor 生产段又出现了把目标插进 tmux 命令串的地方 —— 三条 tmux 控制命令全走后端帧面，精确匹配形只住后端"
    );
    assert!(
        !corpus.contains("-t {"),
        "monitor 生产段里出现了 `-t {{…}}` —— 那条路已经收干净了"
    );
    const SYNTHETIC_BAD: &str =
        "fn zzz_probe(x: &str) -> String {\n    format!(\"tmux kill-session -t {x} 2>&1\")\n}\n";
    assert_eq!(
        bad_of(SYNTHETIC_BAD),
        vec!["zzz_probe".to_string()],
        "本条的尺子在一份**明摆着裸目标**的语料上都不红 —— 它此刻什么都没在守"
    );
    const SYNTHETIC_OK: &str =
        "fn zzz_ok(x: &str) -> String {\n    let t = exact_target(x);\n    format!(\"tmux kill-session -t {t} 2>&1\")\n}\n";
    assert!(
        bad_of(SYNTHETIC_OK).is_empty(),
        "本条的尺子把一份**调了 `exact_target` 的**语料也判红了 —— 它恒红，不是在守"
    );
}

/// ★★ 「同一个口径只有一个家」—— tmux 打印通道的 UTF-8 口径（`INVARIANTS §49`）只住后端
/// `src/backend/common/tmux_utf8.rs`，monitor 这一侧零份（monitor 零处跨 SSH 的 tmux 读）。
///
/// 要求住址：`INVARIANTS §49`（tmux 打印通道必须是 UTF-8，段数下溢出声）。
/// 三件：① 家在、有内容 · ② 家里有下溢谓词、monitor 生产段没有第二份 · ③ 家里两种表示（argv 旗 · env）都在、monitor 不许长出 env 形。
#[test]
fn utf8_client_kou_jing_has_one_home_and_this_side_has_none() {
    let home_path = guard_core::addr::repo_root().join("src/backend/common/tmux_utf8.rs");
    let home = std::fs::read_to_string(&home_path)
        .unwrap_or_else(|e| panic!("读不到后端侧那个家 {home_path:?}：{e}"));
    assert!(
        home.len() > 2_000,
        "backend 那个家只有 {} 字节 —— 没读到内容",
        home.len()
    );
    let (_, corpus) = monitor_production_corpus();
    let body = format!("{}.count() < expected", ".split('\\t')");
    assert!(
        !corpus.contains(&body),
        "monitor 这一侧又长出了一份下溢谓词 —— 解析住后端（`observe/tmux_list.rs`），口径只许一个家"
    );
    assert!(
        home.contains(&body),
        "backend 那个家里找不到下溢谓词 `{body}`"
    );
    for ident in ["UTF8_CLIENT_FLAG", "UTF8_CLIENT_ENV"] {
        let needle = format!("const {ident}:");
        assert!(home.contains(&needle), "backend 那个家里少了 `{needle}`");
        let renamed = format!("const {ident}X:");
        assert!(
            !format!("pub {renamed} (&str, &str) = (\"x\", \"y\");\n").contains(&needle),
            "锚点匹配单位比事实小：`{renamed}` 也算成 `{needle}` 在"
        );
    }
    assert!(
        !corpus.contains("LC_ALL"),
        "monitor 这一侧长出了 env 形 —— 它今天零处跨 SSH 的 tmux 读，更不该自带口径"
    );
}

// ── 后端那一侧：tmux 原语各只住一处（W58）─────────────────────────────

/// 后端生产段里含 `needle` 的文件（相对 `src/backend/`，排好序）。
fn backend_files_with(needle: &str) -> Vec<String> {
    let root = guard_core::addr::backend_src_root();
    let mut hits: Vec<String> = guard_core::walk_tree(&root, &["rs"])
        .into_iter()
        .filter(|(p, src)| guard_core::addr::production_side_of(p, src).contains(needle))
        .map(|(p, _)| {
            p.strip_prefix(&root)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    hits.sort();
    hits.dedup();
    hits
}

/// 一根针：`needle` 只许出现在 `home`（与登记着、等别的块并回再删的 `pending`）里；家里得真有它（正控）。
fn only_at_home(needle: &str, home: &str, pending: &[&str]) {
    let hits = backend_files_with(needle);
    assert!(
        hits.iter().any(|h| h == home),
        "正控失败：家 `{home}` 的生产段里认不出 `{needle}` —— 本条的尺子没在量"
    );
    let stray: Vec<&String> = hits
        .iter()
        .filter(|h| *h != home && !pending.contains(&h.as_str()))
        .collect();
    assert!(
        stray.is_empty(),
        "`{needle}` 只许住 `{home}`，又在这几份的生产段里各写了一份：{stray:?}"
    );
}

/// ★ 挂着 sid 的窗格挑哪个只住宿主口：门（`control/sessions/terminals/gate.rs`）生产段不再自己列窗格。
#[test]
fn the_gate_does_not_list_panes_itself() {
    only_at_home("\"list-panes\"", "host/tmux.rs", &[]);
}

/// ★ 起子进程时摘掉 `TMUX` · `TMUX_PANE`（不当成嵌套 tmux）只经 `common::tmux_utf8::unnested` 一处。
#[test]
fn the_nested_tmux_env_is_removed_through_one_home() {
    let stray = backend_files_with("env_remove(\"TMUX");
    assert!(
        stray.is_empty(),
        "这几份的生产段自己写了 `env_remove(\"TMUX…\")` —— 改调 `common::tmux_utf8::unnested`：{stray:?}"
    );
    only_at_home("TMUX_INHERITED_ENV", "common/tmux_utf8.rs", &[]);
}

/// ★ `TMUX_PANE` 这个名字只写在 `common/tmux_utf8.rs`。
#[test]
fn the_tmux_pane_env_name_has_one_home() {
    only_at_home("\"TMUX_PANE\"", "common/tmux_utf8.rs", &[]);
}

/// ★ 「tmux 这个程序起不来」那一句只在宿主口造（`host::tmux::tmux_unavailable`）。
#[test]
fn tmux_unavailable_is_said_in_one_place() {
    only_at_home("reason.tmux.startFailed", "host/tmux.rs", &[]);
}

/// ★ 精确目标 `=名:` 只拼一处（`common::tmux_utf8::exact_target`，`INVARIANTS §31a`）。
#[test]
fn the_exact_target_is_spelled_in_one_place() {
    only_at_home("\"={", "common/tmux_utf8.rs", &[]);
}
