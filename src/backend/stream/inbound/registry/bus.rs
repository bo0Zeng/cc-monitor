//! 命令表 · cc-bus 总线：`bus-*` · `hooks-diag`。收件箱住这台后端（`control/bus/store.rs`），`bus-*` 那几条是读写它的唯一入口；
//! `cc-bus <动词>` 每一条只是把一句交给这里（`ccm -- --bus-<动词>`）。形状（入参 · 回包 · 码表）在 `control/bus/wire.rs`。

use crate::wire::spec::Feature;

pub(super) const FEATURE: Feature = Feature {
    name: "bus",
    tier: crate::wire::spec::Tier::Core,
    needs: &["machines", super::sessions::FEATURE.name],
    start: &[],
    touches: &[],
    record_cells: None,
    need_items: None,
    relay_tap: None,
    title: Some(|| copy_core::copy_text("main.cmd.openCcBus", &[])),
    summary: "cc-bus：会话之间发信 · 收信 · 看谁在线（命令行入口 `cc-bus <动词>`）",
    skills: &[crate::faces::bus::skill::CC_BUS],
    audience: AUDIENCE,
    cardless: CARDLESS,
    hosted: None,
    flows: &[],
    topics: &[],
    products: &[],
    oneshots: &[],
    commands: &[
        // 名单：各收件箱 ＋ 叫它什么 · 在不在 ＋ 待读多少。
        super::typed::blocking::<crate::faces::bus::bus_list_face::BusListCmd>(
            "谁在线 + 各自待读多少",
        )
        .reads(),
        // 发信：核信封 · 判范围 · 去重 · 限流，收进收件人的收件箱，回那一封与敲不敲。
        super::typed::asynchronous::<crate::control::bus::wire::BusSendCmd>(
            "发一封信：核信封、照规矩收进收件箱",
        )
        .keyed("id"),
        // 驾驶舱读收件箱：只读看尾巴（不推已读位置）。
        super::typed::blocking::<crate::control::bus::wire::BusInboxCmd>(
            "只读看一个 agent 收件箱的尾巴",
        )
        .reads(),
        // 两阶段读：peek 纯读出那一段与令牌，commit 拿令牌推已读位置（`cc-bus recv` ＝ peek 接 commit；Stop 钩子喂回成功之后才 commit）。
        super::typed::blocking::<crate::control::bus::wire::BusPeekCmd>("读新信（不推已读位置）")
            .reads(),
        super::typed::blocking::<crate::control::bus::wire::BusCommitCmd>("推已读位置（比令牌）")
            .cas("token"),
        super::typed::blocking::<crate::control::bus::wire::BusUnreadCmd>("未读几封").reads(),
        // 钩子诊断：这台自己的钩子文件 ＋ stat ⇒ 诊断 ＋ 要加的内容（`control/bus/hooks.rs`）。阻塞档（同步文件 I/O）。
        super::typed::blocking::<crate::faces::bus::hooks_face::HooksDiagCmd>("cc-bus 钩子诊断")
            .reads(),
    ],
};

/// 本功能那几份 agent skill 各归哪几条帧命令（别的功能登的命令归进本功能的 skill 也写在这里），接着本功能登的不进任何 skill 的那几条。
/// 登记处的去处表 `AUDIENCE` 照 `FEATURES` 的先后把各功能这一份拼平；一条命令在全表里恰好一行（`skill_map_tests` 钉）。
const AUDIENCE: &[crate::wire::spec::AudienceRow] = &[
    (
        super::Audience::Skill(crate::faces::bus::skill::CC_BUS.name),
        &[
            "bus-list",
            "bus-send",
            "bus-inbox",
            "bus-peek",
            "bus-commit",
            "bus-unread",
        ],
    ),
    (super::Audience::NoSkill, &["hooks-diag"]),
];

/// 本功能不带命令卡片段的那几份 skill（名 · 为什么）：归它们的命令照它们自己那一套写。
const CARDLESS: &[(&str, &str)] = &[(
    crate::faces::bus::skill::CC_BUS.name,
    "命令面是入口 `cc-bus <动词>`，帧命令由脚本代调",
)];
