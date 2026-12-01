//! 命令表 · 资产：`assets-*` · `ext-*` · `skill-*` · `mcp-*`。

use crate::wire::spec::Feature;

pub(super) const FEATURE: Feature = Feature {
    name: "assets",
    tier: crate::wire::spec::Tier::Optional,
    needs: &["accounts", "bus", "machines", super::sessions::FEATURE.name],
    start: &[],
    touches: &[],
    record_cells: None,
    need_items: None,
    relay_tap: Some(crate::assets::asset_sync::on_relayed),
    title: Some(|| copy_core::copy_text("settingsPanel.nav.ext", &[])),
    summary: "MCP · skill · 各 agent 的插件：各机器上有什么、安装到哪台机器、卸载",
    skills: &[crate::faces::assets::skill::ASSETS],
    audience: AUDIENCE,
    cardless: &[],
    hosted: None,
    flows: &[],
    topics: &[],
    // 扩展页那张表（`ext-list` 与本机那一半 `ext-list-here` 同一件）。
    products: &[crate::wire::spec::Product {
        name: "ext_list",
        tags: &[],
        specimens: crate::faces::assets::ext_list_face::specimens,
    }],
    oneshots: &[],
    commands: &[
    // **资产目录**：这台现扫一次 skill 与项目级 MCP、记进后端自有的
    //   `~/.cc-monitor/assets-catalog.json`（自家状态，经 `Own`，变了才写）、回整份目录 ＋「这台缺什么」的判定。
    //   `-merge` 那条再把另一台后端的整份并进来（同一台取 `gen` 大的整份）。一个用户文件都不写。阻塞档（扫盘）。
    super::typed::blocking::<crate::faces::assets::catalog_face::AssetsCatalogCmd>(
        "本机立即扫描一次并记录，返回完整资产目录 ＋「本机缺少什么」",
    ).target(),
    super::typed::blocking::<crate::faces::assets::catalog_face::AssetsCatalogMergeCmd>(
        "把另一台后端的整份目录并进来",
    ).target(),
    // **资产目录的自动同步**：本机常驻后端沿池里那条 SSH 连接（多开一个 exec 通道，零新连接）
    //   拉远端的目录、并进本机、把远端缺的推过去。写口（`answer_merge`）由这扇门递进去 —— `asset_sync.rs`
    //   自己不直呼它（写口只从本族进来：`Own` 由分派那一层递）。真异步（拨号 / 等远端）。
    super::typed::asynchronous::<crate::faces::assets::assets_sync_face::AssetsSyncCmd>(
        "本机常驻后端沿池里那条 SSH 同步资产目录",
    ).target(),
    // **skill「装到这台」**：`skill-read` 在来源那台读出这个 skill 的全部文件（原文 ＋ 执行位）；
    //   `skill-install-plan` 在要被写的那一台判 —— 差异四态与「不同的要显式说盖」那道闸原样用 AS1 的 `mcp_sync::{diff, plan}`，
    //   可疑项（可执行 · 二进制 · 绝对路径 · `#!` 要的命令）带那台的事实。两条都只读；写经 `Door::put`（CAS）。阻塞档（扫盘）。
    super::typed::blocking::<crate::assets::hub_inner::SkillReadCmd>("读取来源机器上的一个 skill").reads(),
    super::typed::blocking::<crate::assets::hub_inner::SkillPlanCmd>(
        "在目标机器上判断 skill 能否安装",
    ).reads(),
    // MCP 列表成品：user / local / project 三段 ＋ 用过的项目目录 ＋ 读不出来的那几份。阻塞档（同步文件 I/O）。
    super::typed::blocking::<crate::faces::assets::mcp_read_face::McpReadCmd>("本机的 MCP 列表视图数据").reads(),
    // 该家插件装到这台（扩展页经枢纽问被写那台）：`assets/plugin_exec.rs` 照那一家的插件那一格跑它自己的装命令、读退出码，
    //   再列一次确认。不经这台写文件。阻塞档（起子进程、等它）。
    super::typed::blocking::<crate::assets::hub_inner::PluginInstallCmd>(
        "通过该 agent 的插件命令把一个插件安装到本机",
    ).action(),
    // 两台之间「装」那一件的枢纽（skill 与 MCP 同一对）：界面只问本机一次，本机后端向来源那台取、交被写那台判与写（`assets/hub.rs`）。
    //   依赖本进程的可达表 ⇒ 只在流面上（登记行上写 `.stream_only`）。
    super::typed::asynchronous::<crate::faces::assets::ext_hub_face::ExtHubPreview>(
        "安装到多台机器前的预览卡片：本机后端作为枢纽，向各机器查询并合并",
    ).reads()
    .stream_only(
        "枢纽要经本进程的可达表够到来源那台与被写那台；一次性进程里那张表是空的 ⇒ 除了本机对本机什么都问不到。",
    ),
    super::typed::asynchronous::<crate::faces::assets::ext_hub_face::ExtHubApply>(
        "安装到多台机器，本机后端作为枢纽；各机器分别返回结果",
    ).cas("tokens")
    .stream_only(
        "同 `ext-hub-preview`：两头都要经本进程的可达表够到；一次性进程里那张表是空的。",
    ),
    // 扩展页那张表：这台现扫一次、记下（资产目录的写口从这扇门递进去），各台目录合成「条目 × 机器」。
    //   读可达表认出每台的名字 ⇒ 只在流面上。表里有 MCP 行 ⇒ 各台那一格 `mcp` 由这台问到再交（`ext_list_face::with_mcp`）
    //   ⇒ 异步档（扫目录与本机那一份进阻塞池）。
    super::typed::asynchronous::<crate::faces::assets::ext_list_face::ExtListCmd>("设置「扩展」页那张表").reads()
        .places(&[("", "ext_list")])
        .stream_only(
            "它按本进程的可达表认出每台叫什么、连没连上；一次性进程里那张表是空的 ⇒ 只剩本机、别的台全画成「没连上」，是假话。\
             本机那一半另有 `ext-list-here`（同一份 `ext::answer_list`，目录先裁到这台一格 ⇒ 可达表无从参与），它上 CLI 面。",
        ),
    // 〔第二个前端 2026-10-08〕扩展页那张表的**本机那一半**：同一份 `assets::ext::answer_list`，只是目录先裁到这台自己那一格。
    //   凭据在 `ext::columns`：本机那一列**压根不问可达表**（`here` 为真 ⇒ `reachable` 恒真、`key` 恒 `null`、`name` 取目录里那台自报的 label），
    //   可达表只被**别的台**那几列用来认名字与连没连上。裁完一列不剩 ⇒ 可达表无从参与 ⇒ 这一条在一次性进程里与常驻那一个**答得一样真**，
    //   照派生规则（`stream::cli::cli_exposed`）上 CLI 面。
    //   跨机那一整张（别的台叫什么 · 连没连上 · 「装到…」从哪台拿哪一版）仍只在 `ext-list`（它的登记行上写 `.stream_only` 与理由）。
    //   ⚠ 不是把 `ext-list` 加一个参数：上不上 CLI 面按**命令名**派生，同一条命令没法「带这个参数才上」。
    super::typed::blocking::<crate::faces::assets::catalog_face::ExtListHereCmd>(
        "设置「扩展」页表格中本机的部分（不查询可达表）",
    ).reads()
    .places(&[("", "ext_list")]),
    // 用户写 / 改 / 清一个条目的备注：资产目录的写口从这扇门递进去（记进本机自己那一格，随目录同步）。
    super::typed::blocking::<crate::faces::assets::catalog_face::ExtNoteSetCmd>(
        "写 / 改 / 清一个扩展的备注",
    ).target(),
    // 从这台卸一个扩展：装记录里有 ⇒ 只撤装时写的；没有 ⇒ skill 先挪进 `~/.cc-monitor/backups/` 再删，项目级 MCP 删之前的原文记进装记录。判与写都在这台（写经 [`LocalFiles`]，
    //   装记录的写口从这扇门递进去）。
    super::typed::blocking::<crate::faces::assets::ext_list_face::ExtUninstallPreviewCmd>(
        "从本机卸载一个扩展前的预览卡片",
    ).reads(),
    super::typed::blocking::<crate::faces::assets::ext_list_face::ExtUninstallApplyCmd>("从本机卸载一个扩展").cas("token"),
    // 「文件与数据 → 改过的用户文件」那一行的「撤回」：cc-monitor 改过的一份项目级 MCP 配置整份回到改之前的原文（原文记在装记录里，
    //   `assets/ext.rs` 接线 · `assets/mcp_sync_flow.rs` 本体）；之后被改过 ⇒ `stale`、一个字节不动。判与写都在这台（写经 [`LocalFiles`]，装记录的写口从这扇门递进去）。
    super::typed::blocking::<crate::assets::ext::McpRevertCmd>(
        "把 cc-monitor 修改过的一份项目 MCP 配置恢复为修改前的原文",
    ).target(),
    // 同一处那一行之后又被改过、撤不回时的「不再列出」：只摘装记录里「改过」那一格（`assets/ext.rs` 接线 · `assets/mcp_sync_flow.rs` 本体），
    //   那份文件不碰。装记录的写口从这扇门递进去。
    super::typed::blocking::<crate::assets::ext::McpForgetCmd>(
        "不再列出 cc-monitor 改过、之后又被改过的一份项目 MCP 配置",
    ).target(),
    // 〔D 组〕MCP 推 / 拉：每一问只在一台上（`assets/mcp_sync_flow.rs`）；判定原样是 `mcp_sync::answer_with`，写经 [`LocalFiles`]。
    super::typed::blocking::<crate::assets::hub_inner::McpSourceCmd>("安装到其他机器时的来源条目").reads(),
    super::typed::blocking::<crate::assets::hub_inner::McpPreviewCmd>(
        "在目标机器上预览安装后的条目",
    ).reads(),
    super::typed::blocking::<crate::assets::hub_inner::McpApplyCmd>(
        "在目标机器上写入该条目",
    ).action(),
    // 〔D 组〕skill 装 / 卸的写那一半（`assets/skill_flow.rs`）：判（`skill_install`）· 写（[`LocalFiles`]）·
    //   记（`hub_inner::record_here`，写口只从这扇门递进去）同一台。
    super::typed::blocking::<crate::assets::hub_inner::SkillApplyCmd>(
        "在目标机器上写入勾选的 skill 文件",
    ).cas("target"),
    ],
};

/// 本功能那几份 agent skill 各归哪几条帧命令（别的功能登的命令归进本功能的 skill 也写在这里），接着本功能登的不进任何 skill 的那几条。
/// 登记处的去处表 `AUDIENCE` 照 `FEATURES` 的先后把各功能这一份拼平；一条命令在全表里恰好一行（`skill_map_tests` 钉）。
const AUDIENCE: &[crate::wire::spec::AudienceRow] = &[
    (
        super::Audience::Skill(crate::faces::assets::skill::ASSETS.name),
        &[
            "assets-catalog",
            "assets-sync",
            "skill-read",
            "mcp-read",
            "plugin-install",
            "ext-hub-preview",
            "ext-hub-apply",
            "ext-list",
            "ext-note-set",
            "ext-uninstall-preview",
            "ext-uninstall-apply",
            "mcp-project-revert",
            "mcp-project-forget",
            "accounts-mcp-read",
            "accounts-mcp-remove",
            "accounts-mcp-pick",
            "accounts-mcp-sync",
            "ccm-skill-state",
            "ccm-skill-install",
        ],
    ),
    (
        super::Audience::NoSkill,
        &[
            "assets-catalog-merge",
            "skill-install-plan",
            "ext-list-here",
            "mcp-sync-source",
            "mcp-sync-preview",
            "mcp-sync-apply",
            "skill-install-apply",
        ],
    ),
];
