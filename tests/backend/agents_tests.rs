use super::*;

/// 一个不存在的 home。
fn synth_home_absent() -> Option<PathBuf> {
    Some(std::env::temp_dir().join(format!("ccm-registry-absent-{}", std::process::id())))
}
/// 说不出候选路径的那家。
fn synth_home_unknown() -> Option<PathBuf> {
    None
}

/// 注册表每家一条、kind 非空且互不相同。
///
/// ⚠ 重复的 kind 是**静默**坏法：按 kind 问那一格的只会拿到第一条。
#[test]
fn the_registry_names_every_agent_exactly_once() {
    assert!(
        REGISTRY.len() >= 2,
        "注册表只剩 {} 家 —— 有人把某个适配层从表里删了（或抽取坏了）",
        REGISTRY.len()
    );
    let mut kinds: Vec<&str> = REGISTRY.iter().map(|a| a.kind).collect();
    assert!(
        kinds.iter().all(|k| !k.trim().is_empty()),
        "有 agent 的 kind 是空的 ⇒ 它在 wire 上没有身份：{kinds:?}"
    );
    let before = kinds.len();
    kinds.sort_unstable();
    kinds.dedup();
    assert_eq!(
        kinds.len(),
        before,
        "注册表里有**重复的 agent_kind**：{kinds:?}\n\
             ⇒ 按 kind 问的只会拿到第一条，第二条永远无人问到。"
    );
}

/// 上一条的另一半：注册表答得出的 home **就是**各适配层自己那条解析路。
///
/// ⚠ 本条**不断言具体路径**（那取决于跑测试这台机器的 `HOME`/`CLAUDE_CONFIG_DIR`）——
/// 它断言的是"注册表接的是那根管子"：函数指针指错了家（两条都接 claude），
/// 上面两条都还会绿，而后端会把同一个目录报成两个 agent 的家。
#[test]
fn each_registry_entry_asks_its_own_adapter_for_the_home() {
    let claude = REGISTRY
        .iter()
        .find(|a| a.kind == claudecode::AGENT_KIND)
        .expect("注册表里没有 claude 那家");
    assert_eq!(
        (claude.home)(),
        claudecode::home(),
        "claude 那条的 home 指针没接到 `claudecode::home`"
    );
    let cx = REGISTRY
        .iter()
        .find(|a| a.kind == codex::AGENT_KIND)
        .expect("注册表里没有 codex 那家");
    assert_eq!(
        (cx.home)(),
        codex::home(),
        "codex 那条的 home 指针没接到 `codex::home`"
    );
    assert_ne!(
        claudecode::AGENT_KIND,
        codex::AGENT_KIND,
        "两家的 kind 撞了"
    );
}

// 要求：「同一个数写在两处，其中一处一定先腐」· 「加第三种 agent ＝ 在 `agents/` 下加一个目录 ＋ 在注册表里加一行，**不改主程序**」。
// ═══ 起会话事实只有一个家（`agents/<名>/resume.rs` 经注册表 `Adapter.launch`）════════════════
// 要求：「起会话那几格事实只在后端一个家，monitor 经帧或生成物取」。`ccm --agent` 的闭集也从这张注册表派生（`agents::launchable_kinds`）。
// 下面几条对着金样 `agent-profile-golden.tsv` 判。

const PROFILE_GOLDEN: &str = include_str!("../__fixtures__/agent-profile-golden.tsv");

/// 金样 → `(agent, key, value)`（`<empty>` 是空串的写法）。
fn golden_rows() -> Vec<(String, String, String)> {
    PROFILE_GOLDEN
        .lines()
        .filter(|l| !l.trim_start().starts_with('#') && !l.trim().is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            assert_eq!(f.len(), 3, "夹具行不是 3 列：{l:?}");
            let v = if f[2] == "<empty>" { "" } else { f[2] };
            (f[0].to_string(), f[1].to_string(), v.to_string())
        })
        .collect()
}

/// resume 的调用形态：`--` 开头 ＝ flag，否则 ＝ 子命令。
fn resume_kind_of(token: &str) -> &'static str {
    if token.starts_with("--") {
        "flag"
    } else {
        "subcommand"
    }
}

/// ★ 注册表里每一家的起会话事实 == 金样（4 个 key × 2 个 agent，两向：金样里每一家都在注册表里、注册表里每一家都在金样里）。
#[test]
fn the_launch_faces_agree_with_the_golden_table() {
    let rows = golden_rows();
    assert!(
        rows.len() >= 6,
        "只解析出 {} 行 —— 夹具路径或解析坏了",
        rows.len()
    );
    assert!(
        rows.iter().any(|r| r.2.is_empty()),
        "夹具里一行空值都没有 —— `<empty>` 那条路没被走过"
    );
    let golden_agents: std::collections::BTreeSet<&str> =
        rows.iter().map(|r| r.0.as_str()).collect();
    let registered: std::collections::BTreeSet<&str> = REGISTRY
        .iter()
        .filter(|a| a.launch.is_some())
        .map(|a| a.kind)
        .collect();
    assert_eq!(
        golden_agents, registered,
        "金样里的 agent 集 ≠ 注册表里带起会话事实的那几家"
    );
    let mut bad = Vec::new();
    for (agent, key, want) in &rows {
        let f = launch_face_among(REGISTRY, agent)
            .unwrap_or_else(|| panic!("注册表里没有 `{agent}` 的起会话事实"));
        let got = match key.as_str() {
            "default_launcher" => f.default_launcher.to_string(),
            "resume_token" => f.resume_token.to_string(),
            "resume_kind" => resume_kind_of(f.resume_token).to_string(),
            "nested_env" => f.nested_env.join(" "),
            "launch_args" => f.launch_args.join(" "),
            // 先定会话号的那个旗标住绑号那一格（`Bind::Preset { flag }`）。
            "preset_sid" => preset_flag_among(REGISTRY, agent)
                .unwrap_or_default()
                .to_string(),
            // 每一档写成 `档名: 参数 参数`，档与档之间 ` · `。
            "permission" => f
                .permission
                .map(|p| {
                    p.modes
                        .iter()
                        .map(|m| format!("{}: {}", m.value, m.args.join(" ")))
                        .collect::<Vec<_>>()
                        .join(" · ")
                })
                .unwrap_or_default(),
            // 起会话选了模型交给那一家的参数，模型写成 `<模型>`。
            "model_args" => f
                .model_args
                .map(|a| a("<模型>", None).join(" "))
                .unwrap_or_default(),
            // 列模型清单时接在启动器后面的那几个词。
            "model_list" => f.model_list.map(|m| m.args.join(" ")).unwrap_or_default(),
            "self_sid_env" => f.self_sid_env.unwrap_or_default().to_string(),
            // 答题口挂 hook 的那个旗标（注册表 `Adapter.asks`；没有答题口 ⇒ 空）。
            "answer_hook_flag" => crate::agents::ask_face_among(REGISTRY, agent)
                .map(|a| a.launch_flag)
                .unwrap_or_default()
                .to_string(),
            // 有没有账号这一维：与生成器 `render_row` 的 `hasAccounts` 同一个取法（声明了账号载体 `Adapter.account_env`）。
            "has_accounts" => crate::agents::account_env_among(REGISTRY, agent)
                .is_some()
                .to_string(),
            other => panic!("夹具里出现了未知 key `{other}` —— 加一项要来这里表态"),
        };
        if &got != want {
            bad.push(format!("  {agent}.{key}: 期望 {want:?} 实得 {got:?}"));
        }
    }
    assert!(
        bad.is_empty(),
        "起会话事实与金样不一致：\n{}",
        bad.join("\n")
    );
}

/// ★ 「不说是哪一家时起谁」与「凭据文件的行挂在谁名下」各由注册表里**恰一家**声明（两家都声明 ⇒ 谁先谁赢，那是静默）。
#[test]
fn exactly_one_family_is_the_default_and_exactly_one_owns_the_credentials_file() {
    let defaults: Vec<&str> = REGISTRY
        .iter()
        .filter(|a| a.launch.is_some_and(|f| f.is_default))
        .map(|a| a.kind)
        .collect();
    assert_eq!(
        defaults,
        [crate::agents::default_kind()],
        "声明默认的不是恰一家：{defaults:?}"
    );
}

/// ★★ 收 agent 名字的入口只有一种认法（`pick_kind_among`）：没写 / 写空 ⇒ 默认那一家；拼错 ⇒ 报错、列出认得的几家，**不落默认**。
/// 喂一张含夹具家的注册表，期望的名单逐字手写（不从被测的注册表现推）。
#[test]
fn an_agent_name_left_out_is_the_default_and_a_misspelled_one_is_refused() {
    let row = |kind, home, launch| Adapter {
        kind,
        display_name: None,
        home,
        account_env: None,
        assets: None,
        history: None,
        upstream: None,
        mcp: None,
        footprint: None,
        accounts: None,
        records: None,
        processes: None,
        launch,
        compact_request: None,
        clear_request: None,
        shell_prefix: None,
        local: None,
        live: crate::agents::LiveBy::Unknown,
        asks: None,
        attach: None,
    };
    let mut reg: Vec<Adapter> = REGISTRY
        .iter()
        .map(|a| row(a.kind, a.home, a.launch))
        .collect();
    reg.push(row(fake::AGENT_KIND, synth_home_absent, Some(fake::LAUNCH)));
    // 起会话事实按注册表那一行取（`ccm` 的规划只问这一格）：夹具家拿到夹具那一格，注册表外的名字没有，不落到哪一家。
    let face_of = |n: &str| launch_face_among(&reg, n).map(|f| f.adapter_id);
    assert_eq!(face_of(fake::AGENT_KIND), Some(fake::LAUNCH.adapter_id));
    assert_ne!(
        face_of(fake::AGENT_KIND),
        face_of(crate::agents::claudecode::AGENT_KIND)
    );
    for stray in ["gemini", "Claude", ""] {
        assert_eq!(face_of(stray), None, "{stray:?} 拿到了某一家的起会话事实");
    }
    let kind = |n: Option<&str>| pick_kind_among(&reg, n).map(|(k, _)| k);
    // 没写 / 写空 / 只有空白 ⇒ 默认那一家。
    for n in [None, Some(""), Some("  ")] {
        assert_eq!(kind(n), Ok("claude"), "{n:?} 没落到默认那一家");
    }
    // 写了注册表里的一家 ⇒ 就是它（两侧空白不算字）。
    assert_eq!(kind(Some("codex")), Ok("codex"));
    assert_eq!(kind(Some(" fake ")), Ok("fake"));
    // 拼错 / 大小写不对 / 别家的名字 ⇒ 报错，说出那个名字与认得的几家。
    for bad in ["claud", "Codex", "gemini", "claude-code"] {
        let said = kind(Some(bad)).expect_err(&format!("{bad:?} 被认成了某一家"));
        assert_eq!(
            said,
            copy_core::copy_text(
                "beAgents.pick.unknown",
                &[("agent", bad), ("known", "claude / codex / fake")]
            )
        );
    }
    // 生产那张：入口共用的两个口与默认那一家对得上。
    assert_eq!(pick_kind(None).map(|(k, _)| k), Ok(default_kind()));
    assert_eq!(
        pick_route(Some(&AgentKind::new(""))).ok().map(RouteId::id),
        default_launch_among(REGISTRY).map(|(_, f)| f.adapter_id)
    );
}

/// ★ 同一家线上只有一个名字：每条命令收的 `agent` 都是 kind（同 `session-open-facts` 给的那一格），路由名只在后端里面。
/// 收的那一头 kind ⇒ 路由名、路由名本身不认；出的那一头路由名 ⇒ kind（账上留着的别家旧条目照原样）。
#[test]
fn the_wire_names_an_agent_only_by_its_kind() {
    let route = crate::agents::claudecode::UPSTREAM.route_id;
    assert_ne!(
        route,
        crate::agents::claudecode::AGENT_KIND,
        "两个名字今天确实不同（否则这条判不出东西）"
    );
    assert_eq!(
        pick_route(Some(&AgentKind::new(crate::agents::claudecode::AGENT_KIND))).map(RouteId::id),
        Ok(route)
    );
    assert!(
        pick_route(Some(&AgentKind::new(route))).is_err(),
        "路由名不当线上名认"
    );
    assert_eq!(
        kind_of_route(route),
        AgentKind::new(crate::agents::claudecode::AGENT_KIND)
    );
    assert_eq!(kind_of_route("gone-agent"), AgentKind::new("gone-agent"));
}

/// ★ `resume_kind` 那一列不是凭空写的：夹具说 flag 的必须以 `--` 开头，说 subcommand 的必须不以 `--` 开头（从 monitor 搬来）。
#[test]
fn the_resume_kind_column_matches_reality() {
    let r = golden_rows();
    let get = |agent: &str, key: &str| -> String {
        r.iter()
            .find(|x| x.0 == agent && x.1 == key)
            .map(|x| x.2.clone())
            .unwrap_or_else(|| panic!("夹具里缺 {agent}.{key}"))
    };
    for agent in ["claude", "codex"] {
        let kind = get(agent, "resume_kind");
        let token = get(agent, "resume_token");
        match kind.as_str() {
            "flag" => assert!(
                token.starts_with("--"),
                "{agent} 记成 flag 但 token `{token}` 不以 `--` 开头"
            ),
            "subcommand" => assert!(
                !token.starts_with("--") && !token.is_empty(),
                "{agent} 记成 subcommand 但 token `{token}` 不像子命令名"
            ),
            other => panic!("{agent} 的 resume_kind `{other}` 不在 flag/subcommand 里"),
        }
    }
}

/// ★ 一个家：嵌套会话标记这几个名字在后端生产段里只作为串字面量出现在 `agents/claudecode/resume.rs`（恰各一处），
/// `control/sessions/launch/ccm/` 零处（它按注册表读）；monitor 生产树零处（它读生成物）。异源：名字取自金样，不取自被测常量。
#[test]
fn the_launch_facts_are_spelled_in_one_place() {
    let rows = golden_rows();
    // （哪一家, 标记名）：每一家的嵌套标记只住它自己那一格的 `resume.rs`。
    let names: Vec<(String, String)> = rows
        .iter()
        .filter(|r| r.1 == "nested_env" && r.2 != "<empty>")
        .flat_map(|r| {
            r.2.split_whitespace()
                .map(|n| (r.0.clone(), n.to_string()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(!names.is_empty(), "金样里一个嵌套标记都没抽到 —— 抽取坏了");
    let root = guard_core::addr::repo_root();
    let backend: Vec<(String, String)> =
        guard_core::scan_tree_excluding(&root.join("src/backend"), &["rs"], &[])
            .into_iter()
            .map(|(p, raw)| {
                (
                    p.strip_prefix(&root)
                        .unwrap_or(&p)
                        .to_string_lossy()
                        .replace('\\', "/"),
                    guard_core::production_code(&raw),
                )
            })
            .collect();
    let monitor: Vec<(String, String)> =
        guard_core::scan_tree_excluding(&root.join("src/frontend/shell/src"), &["rs"], &[])
            .into_iter()
            .map(|(p, raw)| {
                (
                    p.strip_prefix(&root)
                        .unwrap_or(&p)
                        .to_string_lossy()
                        .replace('\\', "/"),
                    guard_core::production_code(&raw),
                )
            })
            .collect();
    assert!(
        !backend.is_empty() && !monitor.is_empty(),
        "扫描面塌了：后端 {} 份 · monitor {} 份",
        backend.len(),
        monitor.len()
    );
    let mut bad = Vec::new();
    for (kind, n) in &names {
        let lit = format!("\"{n}\"");
        let home = format!("src/backend/agents/{}/resume.rs", family_dir(kind));
        let hits: Vec<&str> = backend
            .iter()
            .filter(|(_, b)| b.contains(&lit))
            .map(|(f, _)| f.as_str())
            .collect();
        if hits != [home.as_str()] {
            bad.push(format!("后端里 {lit} 住在 {hits:?}（该只在 {home}）"));
        }
        for (f, b) in &monitor {
            if b.contains(&lit) {
                bad.push(format!("monitor 生产段 {f} 又写了一份 {lit}（该读生成物）"));
            }
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// 金样里一家的名字 ⇒ 它的适配层目录（`src/backend/agents/<目录>/`）。
fn family_dir(kind: &str) -> &str {
    match kind {
        "claude" => "claudecode",
        other => other,
    }
}

// ── 把前端那份画像**生成出去**（值的家是后端注册表）──
//
// `npm run gen:types` 跑 `cd src/backend && cargo test --lib export_bindings` ⇒ 本条会被它跑到；门禁 `generated` 那一格随后判
// 「已提交的那份与 Rust 源一不一致」。monitor 的起前清洗也读这份生成物（`lib.rs::nested_env_markers`）。

/// 生成物的头。「Do not edit this file manually」那句话是给 `generated-boundary-guard.vitest.ts` 看的，别改措辞。
/// 🔴 与 `TABLE_HEADER_TAIL` 刻意分成两个字面量：`};` 落在列 0 会把测试模块切断（`guard_core::test_module_ranges`）。
const TABLE_HEADER: &str = r#"// 本文件由 `src/backend/agents/mod.rs` 的注册表经 `export_bindings_agent_profile_table` 生成
// （`npm run gen:types`）。Do not edit this file manually.
//
// **前端那份 agent 画像的值来自后端**。值的唯一住址是后端适配层（`agents/<名>/resume.rs`，注册表 `Adapter.launch`），
// `ccm` 按注册表读、界面与 monitor 读这份生成物。
//
// ⚠ **`null` ≠ 空**：`null` = 这一格今天没有（后端 `None`），**不许拿 claude 那份顶上**；
// `[]` 才是「考据过、确实是空的」。
// 工具 / 判活进程那五格不在这里了：判卡型 · 认 tmux 会话是那台后端的事（`toolCards` · 批量停 / 起认窗格的 `agent`）。

export type AgentProfileRow = {
  /** 这张表的键（= `agent-profile-golden.tsv` 第一列，也是 `ccm --agent` 收的那个名字）。 */
  agent: string;
  defaultLauncher: string;
  launcherAlias: string | null;
  resumeKind: "flag" | "subcommand";
  resumeToken: string;
  nestedEnvVars: string[];
  /** 这一家有没有账号这一维（选号 · 跟随上次的号只对有的那一家）。 */
  hasAccounts: boolean;
  /** 这一家认得的模型名（账号页「默认模型」下拉的选项）；`null` ＝ 没考据过。 */
  models: string[] | null;
  /** 消息流里说话的那一方叫什么（卡头 · 刻度悬停）：短名。 */
  speakerName: string;
"#;

/// 接着上面那一段 —— **第一行就是那个收尾的 `};`**（见上面为什么不能合并）。
const TABLE_HEADER_TAIL: &str = r#"};

export const AGENT_PROFILE_TABLE: readonly AgentProfileRow[] = [
"#;

/// `DEFAULT_AGENT` 那一格的头注。
const DEFAULT_HEADER: &str = r#"
/** 不说是哪一家时起的那一家（注册表里声明默认的那一家）：不给 agent 名字 ⇒ 就是它；给了表里没有的名字 ⇒ 拒。 */
"#;

/// 家名表的头注（[`render_family_said`]）。
const FAMILY_HEADER: &str = r#"
/** 注册表每一家对人的叫法（行头那一格，没有起会话面的家也在；没声明 ⇒ 照实的那一句）：键是线上的 kind。 */
export const FAMILY_SAID: Readonly<Record<string, string>> = {
"#;

/// 表外那一格的头注。
const UNSAID_HEADER: &str = r#"
/** 注册表里没有的家（别的版本那台报上来的）对人说的那一句。 */
"#;

/// 一个 TS 串字面量。**这个生成器不做转义** —— 真出现要转义的字符就当场炸，不产坏 TS。
fn ts_str(s: &str) -> String {
    assert!(
        !s.contains('"') && !s.contains('\\'),
        "画像里出现了要转义的字符：{s:?}"
    );
    format!("\"{s}\"")
}

fn render_row(kind: &str, f: &LaunchFace, has_accounts: bool) -> String {
    let list: Vec<String> = f.nested_env.iter().map(|s| ts_str(s)).collect();
    let fields = [
        ("agent", ts_str(kind)),
        ("defaultLauncher", ts_str(f.default_launcher)),
        (
            "launcherAlias",
            f.launcher_alias
                .map(ts_str)
                .unwrap_or_else(|| "null".to_string()),
        ),
        ("resumeKind", ts_str(resume_kind_of(f.resume_token))),
        ("resumeToken", ts_str(f.resume_token)),
        ("nestedEnvVars", format!("[{}]", list.join(", "))),
        ("hasAccounts", has_accounts.to_string()),
        (
            "models",
            f.models.map_or_else(
                || "null".to_string(),
                |m| {
                    format!(
                        "[{}]",
                        m.iter()
                            .map(|c| ts_str(c.value))
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                },
            ),
        ),
        ("speakerName", ts_str(f.speaker_name)),
    ];
    let mut s = String::from("  {\n");
    for (key, value) in fields {
        s.push_str(&format!("    {key}: {value},\n"));
    }
    s.push_str("  },\n");
    s
}

fn render_agent_profile_table() -> String {
    let mut s = String::from(TABLE_HEADER);
    s.push_str(TABLE_HEADER_TAIL);
    for a in REGISTRY {
        if let Some(f) = a.launch {
            s.push_str(&render_row(a.kind, &f, a.account_env.is_some()));
        }
    }
    s.push_str("];\n");
    s.push_str(DEFAULT_HEADER);
    s.push_str(&format!(
        "export const DEFAULT_AGENT: string = {};\n",
        ts_str(crate::agents::default_kind())
    ));
    s.push_str(&render_family_said(REGISTRY));
    s
}

/// 家名表：注册表每一家对人的叫法（[`crate::agents::family_said_among`]，行头那一格；没有起会话面的家也在），
/// 和表外那一格（注册表里没有的家：同一个函数对空表问出来的那一句）。界面只照抄这两样（`agent-profile.ts::displayNameOf`）。
fn render_family_said(registry: &[crate::agents::Adapter]) -> String {
    let mut s = String::from(FAMILY_HEADER);
    for a in registry {
        s.push_str(&format!(
            "  {}: {},\n",
            ts_str(a.kind),
            ts_str(&crate::agents::family_said_among(registry, a.kind))
        ));
    }
    s.push_str("};\n");
    s.push_str(UNSAID_HEADER);
    s.push_str(&format!(
        "export const FAMILY_UNSAID: string = {};\n",
        ts_str(&crate::agents::family_said_among(&[], ""))
    ));
    s
}

/// 生成 `src/frontend/ui/generated/agent-profile-table.ts`（落点之外都在 [export_profile_table_to]）。
#[test]
fn export_bindings_agent_profile_table() {
    export_profile_table_to(
        &guard_core::addr::repo_root().join("src/frontend/ui/generated/agent-profile-table.ts"),
    );
}

/// 家名表写到 [out]：盘上那一份已与现算的逐字节相同 ⇒ 不写、修改时刻不变（壳那棵 `include_str!` 它，写一次就整棵重编）；
/// 不同 · 不在 ⇒ 写成现算的那一份。
fn export_profile_table_to(out: &std::path::Path) {
    let text = render_agent_profile_table();
    if std::fs::read(out).is_ok_and(|was| was == text.as_bytes()) {
        return;
    }
    std::fs::write(out, text).unwrap_or_else(|e| panic!("写不进 {}：{e}", out.display()));
}

/// ★ 家名表那一份内容没变就不写（对着导出那一下本身）：不在 ⇒ 写出来；相同 ⇒ 修改时刻不变；盘上换了别的 ⇒ 写回现算的。
#[test]
fn the_profile_table_is_written_only_when_it_changes() {
    let dir = test_home::scratch("profile-table-write");
    let out = dir.join("agent-profile-table.ts");
    let want = render_agent_profile_table();
    export_profile_table_to(&out);
    assert_eq!(
        std::fs::read_to_string(&out).unwrap(),
        want,
        "不在 ⇒ 写出来"
    );
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
    std::fs::File::options()
        .write(true)
        .open(&out)
        .unwrap()
        .set_modified(old)
        .unwrap();
    export_profile_table_to(&out);
    assert_eq!(
        std::fs::metadata(&out).unwrap().modified().unwrap(),
        old,
        "内容相同还写了一遍"
    );
    std::fs::write(&out, "stale\n").unwrap();
    export_profile_table_to(&out);
    assert_eq!(std::fs::read_to_string(&out).unwrap(), want, "内容变了没写");
    let _ = std::fs::remove_dir_all(&dir);
}

/// ★ 家名表收注册表每一家（不只起会话那几家）：没有起会话面、行头声明了叫法的照抄；没声明的给照实那一句、不露 kind；
/// 表外那一格（别的版本那台报上来的家）也是后端那一句。替身家。
#[test]
fn the_family_name_table_takes_every_row_head_not_only_launchable_ones() {
    use crate::agents::fake;
    let reg = [
        fake::unlaunched_row("stand-said", Some("替身丙")),
        fake::unlaunched_row("stand-unsaid", None),
    ];
    let got = render_family_said(&reg);
    let unsaid = copy_core::copy_text("rsAgents.family.unsaid", &[]);
    assert!(
        got.contains("  \"stand-said\": \"替身丙\",\n"),
        "没有起会话面的家没进家名表：\n{got}"
    );
    assert!(
        got.contains(&format!("  \"stand-unsaid\": \"{unsaid}\",\n")),
        "没声明叫法的家没照实说：\n{got}"
    );
    assert!(
        got.contains(&format!(
            "export const FAMILY_UNSAID: string = \"{unsaid}\";\n"
        )),
        "表外那一格不是后端那一句：\n{got}"
    );
}

/// ★ ccm 不再做 resume 的决定（之后它是 claude 的壳；从 monitor `agent_profile_parity_tests.rs` 搬来）。
#[test]
fn ccm_makes_no_resume_decision_since_it_became_a_shell() {
    let src = guard_core::addr::repo_root().join("src/backend");
    let ccm: String = [
        "control/sessions/launch/ccm/mod.rs",
        "wire/ccm_line/argv.rs",
        "control/sessions/launch/ccm/plan.rs",
    ]
    .iter()
    .map(|f| std::fs::read_to_string(src.join(f)).unwrap_or_else(|e| panic!("读不到 {f}：{e}")))
    .collect::<Vec<_>>()
    .join("\n");
    assert!(
        ccm.len() > 5000,
        "ccm 那三份只有 {} 字节，抽错了？",
        ccm.len()
    );
    assert!(
        !ccm.contains("fn resume_flag(") && !ccm.contains("beArgv.validate.noResume"),
        "`control/sessions/launch/ccm/` 又长出了 resume 的决定 —— ccm 只看不吃 `--resume`。"
    );
}

/// 会话的项目目录 ＝ 记录开头第一条带 `cwd` 的那一条：后面的记录进了子目录也不跟着漂；只读开头，大文件不整读。
#[test]
fn project_dir_is_the_first_cwd_in_the_head_and_reading_is_bounded() {
    let dir = std::env::temp_dir().join(format!("ccm-projdir-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let rec = |cwd: &str| {
        format!(r#"{{"type":"user","cwd":"{cwd}","message":{{"role":"user","content":"q"}}}}"#)
    };
    // 开头一条 /a/proj，后面若干条 /a/proj/sub（shell 进了子目录）。
    let drift = dir.join("drift.jsonl");
    let mut body = String::from("{\"type\":\"mode\",\"mode\":\"normal\"}\n");
    body += &(rec("/a/proj") + "\n");
    for _ in 0..5 {
        body += &(rec("/a/proj/sub") + "\n");
    }
    std::fs::write(&drift, &body).unwrap();
    assert_eq!(
        crate::agents::claudecode::parse::project_dir(&drift).as_deref(),
        Some("/a/proj")
    );

    // 上界：带 cwd 的那一条排在上界之后 ⇒ 读不到（没有越过上界去读）。上界之内 ⇒ 读得到（正控）。
    let pad = |n: u64| {
        format!(
            "{{\"type\":\"mode\",\"pad\":\"{}\"}}\n",
            "x".repeat(n as usize)
        )
    };
    let cap = crate::agents::HEAD_CAP.bytes;
    let far = dir.join("far.jsonl");
    std::fs::write(&far, pad(cap) + rec("/a/proj").as_str() + "\n").unwrap();
    assert_eq!(
        crate::agents::claudecode::parse::project_dir(&far),
        None,
        "上界之后的那一条也被读到了 —— 头部没有上界"
    );
    let near = dir.join("near.jsonl");
    std::fs::write(&near, pad(cap / 2) + rec("/a/proj").as_str() + "\n").unwrap();
    assert_eq!(
        crate::agents::claudecode::parse::project_dir(&near).as_deref(),
        Some("/a/proj")
    );
    std::fs::remove_dir_all(&dir).ok();
}

// ─── 通用层按 kind 显式取（不按注册序取「第一家」）───────────────────────────
//
// 合成注册表上两家同时声明资产面 · MCP 读面 · 账号库 · 找会话文件；问后一家 ⇒ 落到后一家（按注册序取第一家的话会落到前一家）。

fn alpha_skills() -> Option<PathBuf> {
    Some(PathBuf::from("/alpha/skills"))
}
fn beta_skills() -> Option<PathBuf> {
    Some(PathBuf::from("/beta/skills"))
}
fn alpha_project_skills(p: &Path) -> PathBuf {
    p.join(".alpha-skills")
}
fn beta_project_skills(p: &Path) -> PathBuf {
    p.join(".beta-skills")
}
fn alpha_mcp_file() -> Option<PathBuf> {
    Some(PathBuf::from("/alpha/mcp.json"))
}
fn beta_mcp_file() -> Option<PathBuf> {
    Some(PathBuf::from("/beta/mcp.json"))
}
fn no_sightings(_: &[String], _: Option<&Path>) -> Sightings {
    Sightings::default()
}
fn alpha_mcp(_: Option<&Path>, _: &McpLook) -> McpRead {
    McpRead {
        dirs: vec!["alpha".into()],
        ..McpRead::default()
    }
}
fn beta_mcp(_: Option<&Path>, _: &McpLook) -> McpRead {
    McpRead {
        dirs: vec!["beta".into()],
        ..McpRead::default()
    }
}
/// 两家各在自己的根下找：根不是自己那一棵 ⇒ 照实说找错了地方（判据看得出通用层交的是谁的根）。
fn alpha_find(root: &Path, sid: &str) -> Result<PathBuf, String> {
    if root != Path::new("/h/alpha-tree") {
        return Err(format!("alpha: asked under {root:?}"));
    }
    (sid == "alpha-sid")
        .then(|| PathBuf::from("/alpha/rec"))
        .ok_or_else(|| "alpha: not mine".to_string())
}
fn beta_find(root: &Path, sid: &str) -> Result<PathBuf, String> {
    if root != Path::new("/beta-dated") {
        return Err(format!("beta: asked under {root:?}"));
    }
    (sid == "beta-sid")
        .then(|| PathBuf::from("/beta/rec"))
        .ok_or_else(|| "beta: not mine".to_string())
}
fn shared_root(home: &Path) -> PathBuf {
    home.to_path_buf()
}
fn no_email(_: &Path) -> Option<String> {
    None
}
fn no_line(_: &crate::agents::Line<'_>) -> Result<Option<Translated>, String> {
    Ok(None)
}
fn no_sid(_: &Path) -> Option<String> {
    None
}

const fn records(find: fn(&Path, &str) -> Result<PathBuf, String>) -> RecordFace {
    RecordFace {
        parse: no_line,
        sid: no_sid,
        is_session_file: |_| false,
        tree: None,
        activity: None,
        chain: None,
        find_session: find,
        branch: None,
        drift: None,
        text: None,
        delete: None,
        archive: None,
        response_id: None,
        run_of: None,
        child_link: None,
        children: None,
        project_dir: None,
        background: None,
        mcp_said: None,
        quiet_unread: None,
        skim: None,
        beats: None,
    }
}

const fn accounts(config_file: &'static str) -> AccountsFace {
    AccountsFace {
        identity: &[],
        shared: &[],
        shared_on_demand: &[],
        config_file,
        mcp: None,
        mcp_logins: None,
        shared_root,
        email_in: no_email,
        login: None,
        api_key: None,
        sign_in: None,
        session_env: crate::agents::SessionEnvKeys {
            config_dir: "",
            base_url: None,
            settings_may_set_base_url: |_, _, _| false,
            long_token: None,
        },
        trust: None,
        renew: crate::agents::Renew::Anytime,
    }
}

fn two_families() -> Vec<Adapter> {
    let row = |kind: &'static str,
               assets: AssetFace,
               mcp: fn(Option<&Path>, &McpLook) -> McpRead,
               acc: AccountsFace,
               find: fn(&Path, &str) -> Result<PathBuf, String>| Adapter {
        kind,
        display_name: None,
        home: synth_home_unknown,
        account_env: None,
        assets: Some(assets),
        history: None,
        upstream: None,
        mcp: Some(McpFace {
            read: mcp,
            login: Some(|n| vec!["/m".to_string(), n.to_string()]),
            sign_in: None,
            needs_login_file: None,
        }),
        footprint: None,
        accounts: Some(acc),
        records: Some(records(find)),
        processes: None,
        launch: None,
        compact_request: None,
        clear_request: None,
        shell_prefix: None,
        local: None,
        live: crate::agents::LiveBy::Unknown,
        asks: None,
        attach: None,
    };
    vec![
        row(
            "alpha",
            AssetFace {
                scan: no_sightings,
                skills_root: alpha_skills,
                project_skills_root: alpha_project_skills,
                user_mcp_file: alpha_mcp_file,
                project_mcp_file: ".alpha-mcp.json",
                servers_key: "servers",
                plugins: |_| Vec::new(),
                plugin_cells: None,
                session_scan: |_, _| crate::agents::SessionAssets::default(),
                builtin_commands: &[],
                skills_slash: false,
            },
            alpha_mcp,
            accounts("alpha.json"),
            alpha_find,
        ),
        row(
            "beta",
            AssetFace {
                scan: no_sightings,
                skills_root: beta_skills,
                project_skills_root: beta_project_skills,
                user_mcp_file: beta_mcp_file,
                project_mcp_file: ".beta-mcp.json",
                servers_key: "servers",
                plugins: |_| Vec::new(),
                plugin_cells: None,
                session_scan: |_, _| crate::agents::SessionAssets::default(),
                builtin_commands: &[],
                skills_slash: false,
            },
            beta_mcp,
            accounts("beta.json"),
            beta_find,
        ),
    ]
}

#[test]
fn each_question_lands_on_the_family_it_names_not_the_first_one() {
    let reg = two_families();
    let proj = Path::new("/p");
    assert_eq!(
        skill_root_among(&reg, "beta", None),
        Some(PathBuf::from("/beta/skills"))
    );
    assert_eq!(
        skill_root_among(&reg, "beta", Some(proj)),
        Some(PathBuf::from("/p/.beta-skills"))
    );
    assert_eq!(
        skill_root_among(&reg, "alpha", None),
        Some(PathBuf::from("/alpha/skills"))
    );
    assert_eq!(
        mcp_read_among(&reg, "beta", None, &McpLook::default()).map(|r| r.dirs),
        Some(vec!["beta".to_string()])
    );
    assert_eq!(
        accounts_face_among(&reg, "beta").map(|a| a.config_file),
        Some("beta.json")
    );
    // 认不出的那一家 ⇒ 没有，不落到第一家。
    assert_eq!(skill_root_among(&reg, "gamma", None), None);
    assert!(mcp_read_among(&reg, "gamma", None, &McpLook::default()).is_none());
    assert!(accounts_face_among(&reg, "gamma").is_none());
}

/// 按 sid 找：每一家在**它自己的**记录根下找（记录树那一家 ⇒ 家目录下那棵树；合成历史那一家 ⇒ 它自己报的根），谁认得算谁。
#[test]
fn finding_a_session_asks_every_family_under_its_own_root() {
    let mut reg = two_families();
    if let Some(r) = reg[0].records.as_mut() {
        r.tree = Some(crate::agents::RecordTree {
            root: |h| h.join("alpha-tree"),
            file_name: |sid| format!("{sid}.a"),
        });
    }
    reg[1].home = || Some(PathBuf::from("/beta-home"));
    reg[1].history = Some(crate::agents::HistoryFace {
        sessions: |_| Vec::new(),
        excerpt: |_| String::new(),
        roots: |hs| hs.iter().map(|_| PathBuf::from("/beta-dated")).collect(),
    });
    let home = Path::new("/h");
    let at = |reg: &[Adapter], sid| find_session_in_among(reg, home, sid).map(|s| (s.root, s.file));
    assert_eq!(
        at(&reg, "beta-sid"),
        Ok((PathBuf::from("/beta-dated"), PathBuf::from("/beta/rec")))
    );
    assert_eq!(
        at(&reg, "alpha-sid"),
        Ok((PathBuf::from("/h/alpha-tree"), PathBuf::from("/alpha/rec")))
    );
    assert_eq!(at(&reg, "nobody"), Err("alpha: not mine".to_string()));
    // 说不出根的那一家不问（这里 beta 没有根 ⇒ 只剩 alpha 那一句）。
    reg[1].history = None;
    assert_eq!(at(&reg, "beta-sid"), Err("alpha: not mine".to_string()));
}

/// 请求里没说是哪一家时那几处只认默认起的那一家（它也声明了那一格）：没有默认那一家 ⇒ 说不出（`None`，照实拒），
/// 不另找「恰一家声明了那一格」。
#[test]
fn the_unnamed_family_is_only_the_default_one() {
    let reg = two_families();
    assert_eq!(asset_default_among(&reg), None);
    assert_eq!(account_kind_among(&reg, None), None);
    assert_eq!(
        asset_default_among(&reg[1..]),
        None,
        "只剩一家、它又不是默认 ⇒ 照样说不出"
    );
    // 生产注册表上默认那一家声明了资产面与账号面。
    for (what, got) in [
        ("账号库缺省那一家", crate::agents::account_kind(None)),
        (
            "资产面缺省那一家",
            crate::agents::asset_default_among(crate::agents::REGISTRY),
        ),
    ] {
        assert!(got.is_some(), "生产注册表上「{what}」说不出是哪一家");
    }
}

/// 「这一问是哪一家的」按面取只判一处（[`kind_with_face_among`]）：说了家 ⇒ 那一家、得声明了那一面；
/// 没说 ⇒ 默认起的那一家、它声明了那一面才算。账号面 · MCP 面 · 资产面那三问都照它答，面不同各看各的那一格。
#[test]
fn which_family_a_question_belongs_to_is_judged_once_per_face() {
    let mut reg = two_families();
    reg[1].launch = Some(LaunchFace {
        is_default: true,
        ..crate::agents::fake::LAUNCH
    });
    let accounts = |a: &Adapter| a.accounts.is_some();
    let mcp = |a: &Adapter| a.mcp.is_some();
    assert_eq!(
        kind_with_face_among(&reg, Some("alpha"), accounts),
        Some("alpha")
    );
    assert_eq!(
        kind_with_face_among(&reg, Some("gamma"), accounts),
        None,
        "认不出"
    );
    assert_eq!(
        kind_with_face_among(&reg, None, accounts),
        Some("beta"),
        "没说 ⇒ 默认那一家"
    );
    reg[0].mcp = None;
    assert_eq!(
        kind_with_face_among(&reg, Some("alpha"), mcp),
        None,
        "alpha 没声明 MCP 面"
    );
    assert_eq!(
        kind_with_face_among(&reg, Some("alpha"), accounts),
        Some("alpha"),
        "别的面不受牵连"
    );
    reg[1].accounts = None;
    assert_eq!(
        kind_with_face_among(&reg, None, accounts),
        None,
        "默认那一家没声明账号面"
    );
    assert_eq!(kind_with_face_among(&reg, None, mcp), Some("beta"));
    // 三个按面的名字就是它绑上那一面：与它逐问同答。
    for agent in [None, Some("alpha"), Some("beta"), Some("gamma")] {
        assert_eq!(
            account_kind_among(&reg, agent),
            kind_with_face_among(&reg, agent, accounts)
        );
    }
    for agent in ["alpha", "beta", "gamma"] {
        assert_eq!(
            mcp_kind_among(&reg, agent),
            kind_with_face_among(&reg, Some(agent), mcp)
        );
    }
    assert_eq!(
        asset_default_among(&reg),
        kind_with_face_among(&reg, None, |a| a.assets.is_some())
    );
}

/// 资产面一家一份：声明了的每一家都列（注册序）；请求说了家 ⇒ 那一家（没声明资产面 · 认不出 ⇒ `None`）；
/// 没说 ⇒ 默认起的那一家；两家都声明、又都不是默认 ⇒ 说不出（不按注册序挑）。
#[test]
fn every_family_with_an_asset_face_gets_its_own_and_the_default_answers_the_unnamed() {
    let mut reg = two_families();
    assert_eq!(asset_kinds_among(&reg), vec!["alpha", "beta"]);
    assert_eq!(
        asset_default_among(&reg),
        None,
        "两家都声明、谁都不是默认 ⇒ 说不出"
    );
    reg[1].launch = Some(LaunchFace {
        is_default: true,
        ..crate::agents::fake::LAUNCH
    });
    assert_eq!(
        asset_default_among(&reg),
        Some("beta"),
        "没说 ⇒ 默认起的那一家"
    );
    reg[0].assets = None;
    assert_eq!(asset_kinds_among(&reg), vec!["beta"]);
    reg[1].assets = None;
    assert_eq!(
        asset_default_among(&reg),
        None,
        "默认那一家没声明资产面 ⇒ 说不出"
    );
}

/// 账 · 表 · 路由键里存着的路由名只在 [`route_named`] 这一处换成 [`RouteId`]：认路由名、不认 kind、不认注册表里没有的。
/// 按路由名查的那几个只收 `RouteId` ⇒ kind 的串交不进去（交进去编不过）。
#[test]
fn a_stored_route_name_becomes_a_route_id_in_one_place() {
    let route = crate::agents::claudecode::UPSTREAM.route_id;
    let id = route_named(route).expect("注册表里那一家的路由名认得");
    assert_eq!(id.id(), route);
    assert_eq!(
        Ok(id),
        pick_route(Some(&AgentKind::new(crate::agents::claudecode::AGENT_KIND)))
    );
    assert_eq!(
        route_named(crate::agents::claudecode::AGENT_KIND),
        None,
        "kind 不当路由名认"
    );
    assert_eq!(route_named("gone-agent"), None);
    assert!(usage_of(id).is_some());
    assert!(quota_read_of(id).is_some());
    assert!(window_slot_of(id).is_some() && window_key_of(id).is_some());
}

// ── 聊天附件的引用写法（各家适配层的 `attach` 那一格）────────────────

fn att<'a>(name: &'a str, abs: &'a str, rel: &'a str) -> AttachRef<'a> {
    AttachRef { name, abs, rel }
}

/// ★ Claude：图片单独粘绝对路径（收成图片附件），别的文件正文后面一行一个 `@相对路径`；终端没了要恢复 ⇒ 全写成行（图写绝对路径）。
#[test]
fn claude_pastes_images_and_mentions_files_with_at() {
    let refs = [
        att(
            "a.png",
            "/w/.ccm-attach/1023-1529-a3f2/a.png",
            ".ccm-attach/1023-1529-a3f2/a.png",
        ),
        att(
            "login.css",
            "/w/.ccm-attach/1023-1529-7c01/login.css",
            ".ccm-attach/1023-1529-7c01/login.css",
        ),
    ];
    let got = typed_with(claudecode::AGENT_KIND, "截图在这", &refs);
    assert_eq!(got.pastes, ["/w/.ccm-attach/1023-1529-a3f2/a.png"]);
    assert_eq!(got.text, "截图在这\n@.ccm-attach/1023-1529-7c01/login.css");
    assert_eq!(
        got.first_say,
        "截图在这\n/w/.ccm-attach/1023-1529-a3f2/a.png\n@.ccm-attach/1023-1529-7c01/login.css"
    );
}

/// Codex：图同 Claude；别的文件只写相对路径（没有 `@` 展开）。
#[test]
fn codex_pastes_images_and_writes_plain_relative_paths() {
    let refs = [
        att(
            "a.jpg",
            "/w/.ccm-attach/1023-1529-a3f2/a.jpg",
            ".ccm-attach/1023-1529-a3f2/a.jpg",
        ),
        att(
            "r.csv",
            "/w/.ccm-attach/1023-1529-7c01/r.csv",
            ".ccm-attach/1023-1529-7c01/r.csv",
        ),
    ];
    let got = typed_with(codex::AGENT_KIND, "", &refs);
    assert_eq!(got.pastes, ["/w/.ccm-attach/1023-1529-a3f2/a.jpg"]);
    assert_eq!(got.text, ".ccm-attach/1023-1529-7c01/r.csv");
}

/// 认不出是哪一家 ⇒ 全写相对路径、一行一个，一张都不粘；没有附件 ⇒ 原样。
#[test]
fn an_unknown_agent_gets_relative_lines_and_no_attachment_means_no_change() {
    let refs = [att(
        "a.png",
        "/w/.ccm-attach/1023-1529-a3f2/a.png",
        ".ccm-attach/1023-1529-a3f2/a.png",
    )];
    let got = typed_with("nobody", "看图", &refs);
    assert!(got.pastes.is_empty());
    assert_eq!(got.text, "看图\n.ccm-attach/1023-1529-a3f2/a.png");
    let plain = typed_with(claudecode::AGENT_KIND, "接着改", &[]);
    assert_eq!((plain.text.as_str(), plain.pastes.len()), ("接着改", 0));
    assert_eq!(plain.first_say, "接着改");
}

/// Claude 那一行的 MCP 那一格：改一个服务器只动 `mcpServers` 里那一条，别的顶层键原样（逐字节）、BOM 留着；
/// 删一条别的服务器还在；读不懂的不出新原文。
#[test]
fn claude_mcp_cells_change_one_server_and_leave_the_rest() {
    let cells = crate::agents::claudecode::ADAPTER
        .accounts
        .and_then(|a| a.mcp)
        .expect("Claude 声明了 MCP 那一格");
    assert_eq!(cells.file, ".claude.json");
    let text = "\u{feff}{\n  \"numStartups\": 3,\n  \"mcpServers\": {\n    \"a\": {\"command\": \"a\"},\n    \"b\": {\"command\": \"b\"}\n  },\n  \"tipsHistory\": {\"x\": 1.0}\n}\n";
    let read = (cells.read)(text).expect("读得懂");
    assert_eq!(read.keys().collect::<Vec<_>>(), vec!["a", "b"]);
    let added = (cells.edit)(text, "c", Some(&serde_json::json!({ "command": "c" }))).unwrap();
    assert!(added.starts_with('\u{feff}'), "BOM 留着");
    assert!(
        added.contains("\"numStartups\": 3,\n") && added.contains("\"tipsHistory\": {\"x\": 1.0}")
    );
    assert_eq!(
        (cells.read)(&added).unwrap().keys().collect::<Vec<_>>(),
        vec!["a", "b", "c"]
    );
    let removed = (cells.edit)(&added, "a", None).unwrap();
    let left = (cells.read)(&removed).unwrap();
    assert_eq!(left.keys().collect::<Vec<_>>(), vec!["b", "c"]);
    assert_eq!(left["b"], serde_json::json!({ "command": "b" }));
    assert!(
        removed.contains("\"tipsHistory\": {\"x\": 1.0}"),
        "别的顶层键原样"
    );
    assert!((cells.edit)("[1]", "a", None).is_err());
    let fresh = (cells.edit)("", "a", Some(&serde_json::json!({}))).unwrap();
    assert_eq!(
        (cells.read)(&fresh).unwrap().keys().collect::<Vec<_>>(),
        vec!["a"]
    );
}

/// MCP 面逐家问：声明了的每一家都列（注册序）；问哪一家只收家名 ⇒ 那一家（没声明 · 认不出 ⇒ `None`），没有不说家的那一问。
#[test]
fn every_family_with_an_mcp_face_is_asked_by_its_own_name() {
    let mut reg = two_families();
    assert_eq!(mcp_kinds_among(&reg), vec!["alpha", "beta"]);
    assert_eq!(mcp_kind_among(&reg, "beta"), Some("beta"));
    assert_eq!(mcp_kind_among(&reg, "gamma"), None);
    reg[1].mcp = None;
    assert_eq!(mcp_kinds_among(&reg), vec!["alpha"]);
    assert_eq!(mcp_kind_among(&reg, "beta"), None, "beta 没声明 MCP 面");
    assert_eq!(mcp_kind_among(&reg, "alpha"), Some("alpha"));
}

/// 登录 MCP 那一格照服务器名拼 argv，名字恰在里面；没声明那一格 ⇒ 那一项不出。替身家（假 agent 声明了它）。
#[test]
fn mcp_login_line_carries_the_server_name_and_an_undeclared_cell_gives_none() {
    let full = crate::agents::fake::full_row(|| None);
    let reg = [full];
    let kind = crate::agents::fake::AGENT_KIND;
    let login = mcp_login_argv_among(&reg, kind, "my srv").expect("声明了登录");
    assert_eq!(
        login.iter().filter(|w| w.as_str() == "my srv").count(),
        1,
        "服务器名恰在一处：{login:?}"
    );
    assert_eq!(login.last().map(String::as_str), Some("my srv"));
    let bare = [Adapter {
        mcp: Some(crate::agents::fake::MCP_NO_LOGIN),
        ..crate::agents::fake::full_row(|| None)
    }];
    assert_eq!(mcp_login_argv_among(&bare, kind, "my srv"), None);
    assert_eq!(
        mcp_login_argv_among(&reg, "gamma", "my srv"),
        None,
        "认不出的那一家"
    );
}

#[test]
fn a_family_declaring_plugin_cells_puts_its_spelling_in_install_and_remove_and_reads_its_list() {
    let reg = crate::agents::fake::two_families();
    let c = crate::agents::plugin_cells_among(reg, "fake").expect("声明了插件那一格的家要出那一格");
    assert_eq!(
        (c.install)("shelf/widget"),
        ["fakeagent", "gadget", "fit", "shelf/widget"]
    );
    assert_eq!(
        (c.remove)("shelf/widget"),
        ["fakeagent", "gadget", "drop", "shelf/widget"]
    );
    assert_eq!((c.list)(), ["fakeagent", "gadget", "roster"]);
    assert_eq!(
        (c.read_list)("shelf/widget 1.2 on\nyard/lamp - off\n"),
        Some(vec![
            crate::agents::PluginListed {
                key: "shelf/widget".into(),
                name: "widget".into(),
                version: Some("1.2".into()),
                on: true,
            },
            crate::agents::PluginListed {
                key: "yard/lamp".into(),
                name: "lamp".into(),
                version: None,
                on: false,
            },
        ])
    );
    for unreadable in ["{\"installed\": []}", "lamp - off\n"] {
        assert_eq!(
            (c.read_list)(unreadable),
            None,
            "读不懂的输出说读不懂，不猜：{unreadable}"
        );
    }
}

#[test]
fn a_family_without_plugin_cells_offers_none_of_the_three() {
    let reg = crate::agents::fake::two_families();
    assert!(crate::agents::plugin_cells_among(reg, "fake").is_some());
    assert!(
        crate::agents::plugin_cells_among(reg, "fake2").is_none(),
        "没声明的那一家装 · 删 · 列都不出"
    );
    assert!(crate::agents::plugin_cells_among(reg, "nobody").is_none());
}

/// 「这台装的那一家是哪一版」只一个家无关的函数（[`crate::agents::installed_version`]）：照那一家 `HookGate` 声明的命令名与包名找。
/// 两个替身家声明不同的包名 ⇒ 各读各的；原生安装（真身文件名就是版本）也认；包名对不上 · 版本串怪形 ⇒ `None`。
#[cfg(unix)]
#[test]
fn one_family_free_function_reads_the_installed_version_by_the_declared_package() {
    use crate::agents::{installed_version, HookGate};
    use std::os::unix::fs::symlink;
    let root = test_home::scratch("hookver");
    let bin = root.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    // npm 那一形：`bin/<命令>` 链到 `lib/node_modules/<包>/<入口>`，包目录里一份 `package.json`。
    let npm = |cmd: &str, pkg: &str, json: &str| {
        let dir = root.join("lib/node_modules").join(pkg);
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::write(dir.join("package.json"), json).unwrap();
        std::fs::write(dir.join("bin/run.js"), "").unwrap();
        symlink(dir.join("bin/run.js"), bin.join(cmd)).unwrap();
    };
    npm(
        "fakeagent",
        "@fake/agent",
        r#"{"name":"@fake/agent","version":"1.2.3"}"#,
    );
    npm(
        "otheragent",
        "@other/agent",
        r#"{"name":"@other/agent","version":"4.5.6"}"#,
    );
    npm(
        "oddagent",
        "@odd/agent",
        r#"{"name":"@odd/agent","version":"1.2"}"#,
    );
    npm(
        "betaagent",
        "@beta/agent",
        r#"{"name":"@beta/agent","version":"1.2.3-beta.1"}"#,
    );
    // 原生那一形：真身文件名就是版本。
    std::fs::create_dir_all(root.join("versions")).unwrap();
    std::fs::write(root.join("versions/7.8.9"), "").unwrap();
    symlink(root.join("versions/7.8.9"), bin.join("nativeagent")).unwrap();

    let path = bin.to_string_lossy().to_string();
    let gate = |command: &'static str, package: &'static str| HookGate {
        min_version: [0, 0, 1],
        command,
        package,
    };
    let read = |g: HookGate| installed_version(&g, Some(&path));
    let fake = crate::agents::fake::GATE;
    assert_eq!(fake.command, crate::agents::fake::DEFAULT_COMMAND);
    assert_eq!(read(fake), Some([1, 2, 3]), "替身家照它声明的包名读");
    assert_eq!(
        read(gate("otheragent", "@other/agent")),
        Some([4, 5, 6]),
        "另一家同一个函数、各读各的"
    );
    assert_eq!(
        read(gate("nativeagent", "@native/agent")),
        Some([7, 8, 9]),
        "原生安装认文件名"
    );
    assert_eq!(
        read(gate("fakeagent", "@other/agent")),
        None,
        "包名对不上不算"
    );
    assert_eq!(
        read(gate("oddagent", "@odd/agent")),
        None,
        "版本只两段 ⇒ 认不出"
    );
    assert_eq!(
        read(gate("betaagent", "@beta/agent")),
        None,
        "带预发布尾巴 ⇒ 认不出"
    );
    assert_eq!(
        read(gate("nobody", "@no/body")),
        None,
        "PATH 上没有那个命令"
    );
    assert_eq!(installed_version(&fake, None), None, "没有 PATH ⇒ 认不出");
}

/// 合成历史按号：替身家声明合成历史面、两个号各一份会话（账号 0 的家 · 具名号的家）⇒ 注册表那一格交两份、各在自己的家底下。
/// 经注册表那一行的合成历史面问，不认哪一家。
#[test]
fn each_account_home_of_a_synth_history_family_lists_its_own_sessions() {
    use crate::agents::fake::runs::history as chats;
    use crate::agents::AccountHome;
    let base = test_home::scratch("synth-accounts");
    let (zero, b) = (base.join("chats-0"), base.join("chats-b"));
    for (home, sid) in [(&zero, "s-zero"), (&b, "s-b")] {
        let root = chats::records_root(home);
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join(chats::file_name(sid)),
            format!("{{\"chat\":\"{sid}\",\"dir\":\"/w\",\"said\":\"hi\"}}\n"),
        )
        .unwrap();
    }
    let homes = [
        AccountHome {
            account: None,
            home: zero.clone(),
        },
        AccountHome {
            account: Some("b".into()),
            home: b.clone(),
        },
    ];
    let reg = [chats::row(|| None)];
    let face = adapter_among(&reg, chats::KIND)
        .and_then(|a| a.history)
        .expect("替身家声明了合成历史面");
    let mut got: Vec<(String, bool, bool)> = (face.sessions)(&homes)
        .into_iter()
        .map(|s| (s.sid, s.path.starts_with(&zero), s.path.starts_with(&b)))
        .collect();
    got.sort();
    assert_eq!(
        got,
        vec![
            ("s-b".to_string(), false, true),
            ("s-zero".to_string(), true, false),
        ],
        "两个号各一份 ⇒ 各在自己的家底下"
    );
    let _ = std::fs::remove_dir_all(&base);
}

/// ★ shell 前缀：注册表每一家都声明了、都是 `!`（逐行查，不点名哪一家）；认不出的家 ⇒ `None`；
/// `shell_prefixes()` 去重后正是各家声明的那几个，没有前缀的家不列。
#[test]
fn every_family_declares_bang_as_its_shell_prefix() {
    for a in REGISTRY {
        assert_eq!(a.shell_prefix, Some("!"), "{} 的 shell 前缀", a.kind);
        assert_eq!(shell_prefix_of(a.kind), Some("!"));
    }
    assert_eq!(shell_prefix_of("夹具·认不出"), None);
    assert_eq!(shell_prefixes(), vec!["!"]);
    let row = |p| Adapter {
        shell_prefix: p,
        ..crate::agents::fake::bare_row(crate::agents::fake::home)
    };
    let reg = [row(Some("!")), row(None), row(Some("$")), row(Some("!"))];
    assert_eq!(
        shell_prefixes_among(&reg),
        vec!["!", "$"],
        "去重、没有前缀的不列、照注册表的先后"
    );
}

// ── 条目上写不写家名 · 一家的叫法（`unless_default` · `said_when_several` · `family_said_among`）────────

/// ★ 默认那一家不写家名：是默认那一家 ⇒ 不写；别家 ⇒ 写它的 kind；没交默认那一家 ⇒ 都写。
#[test]
fn only_the_default_family_goes_unnamed() {
    assert_eq!(unless_default("alpha", Some("alpha")), None);
    assert_eq!(unless_default("beta", Some("alpha")), Some("beta"));
    assert_eq!(unless_default("alpha", None), Some("alpha"));
}

/// ★ 一张单子每条写不写家的叫法：缺家的算默认那一家（明写它的与缺家的同一家）；认出来的家去重后不止一家 ⇒ 每条写各自的叫法，
/// 只一家 ⇒ 都不写；没有默认那一家时缺家的算另一家、那几条不写。叫法照行头声明的，认不出 ⇒ 「未声明」那一句、不露 kind。
#[test]
fn families_are_named_on_a_list_only_when_it_holds_several() {
    let registry = [
        crate::agents::fake::family_row("alpha", "CCM_A_DIR", "a", true, || None),
        crate::agents::fake::family_row("beta", "CCM_B_DIR", "b", false, || None),
    ];
    let a = crate::agents::fake::said_of("alpha").to_string();
    let b = crate::agents::fake::said_of("beta").to_string();
    assert_eq!(
        said_when_several(&registry, Some("alpha"), &[None, Some("alpha")]),
        vec![None, None],
        "缺家的与明写默认那一家的是同一家 ⇒ 只一家、都不写"
    );
    assert_eq!(
        said_when_several(
            &registry,
            Some("alpha"),
            &[None, Some("beta"), Some("alpha")]
        ),
        vec![Some(a.clone()), Some(b.clone()), Some(a)],
    );
    assert_eq!(
        said_when_several(&registry, None, &[None, Some("beta")]),
        vec![None, Some(b)],
        "没有默认那一家：缺家的算另一家、它那条不写"
    );
    assert_eq!(
        family_said_among(&registry, "gamma"),
        copy_core::copy_text("rsAgents.family.unsaid", &[])
    );
    assert!(!family_said_among(&registry, "gamma").contains("gamma"));
}
