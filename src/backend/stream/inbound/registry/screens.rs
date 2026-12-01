//! 命令表 · 远端屏幕：`screen-*`。屏是这台后端的一个托管进程（`ccm -- --screen-run <id>`），远端那一头搬 RFB 字节是
//! `ccm -- --screen-attach <id>`；本体住整包 `backend-screens`，命令的本机那一半在 `control/screens/`，帧面薄壳在 `faces/screens/`。

use crate::wire::spec::{Feature, FlowSpec, HostedForm};
use crate::wire::Topic;

/// 屏的画面流：界面里那一格（noVNC）经通道开一条「流」连某块屏（本机直连 · 别台经池里那条连接跑 `--screen-attach`）。
const FLOWS: &[FlowSpec] = &[FlowSpec {
    name: crate::faces::screens::stream_face::VIEW_OP,
    summary: "查看一块屏幕：原样转发 RFB 字节（带 hold 的连接是持有者）",
    open: crate::faces::screens::stream_face::open,
}];

pub(super) const FEATURE: Feature = Feature {
    name: "screens",
    tier: crate::wire::spec::Tier::Core,
    needs: &[super::sessions::FEATURE.name],
    // 屏没了（屏进程自己收场 · 崩 · 被杀 · 那台重启过，不走 screen-close）也收它的操作者会话：只在常驻这一个进程里盯。
    start: &[crate::wire::spec::StartSpec {
        name: "screen-operator-watch",
        run: crate::faces::screens::task_face::watch,
    }],
    touches: &[],
    record_cells: None,
    need_items: None,
    relay_tap: None,
    title: Some(|| copy_core::copy_text("main.cmd.openScreens", &[])),
    summary:
        "远程屏幕：在一台机器上打开一块虚拟屏幕，查看 · 点击 · 输入文字 · 等待画面，用户可随时接管",
    skills: &[crate::faces::screens::skill::SCREENS],
    audience: AUDIENCE,
    cardless: CARDLESS,
    // 屏进程与搬 RFB 字节那一跳：`ccm -- --screen-run …` · `ccm -- --screen-attach …`（起屏的是 `control::screens::open`）。
    hosted: Some(HostedForm {
        args: crate::screens::hosted_args,
        // 跑它那一格由帧面包一层：带 hold 的那一跳退了（持有结束、录制收好）再投递。
        run: crate::faces::screens::hosted_process,
        gap: Some(crate::screens::hosted_gap),
    }),
    flows: FLOWS,
    topics: &[Topic::Screens],
    products: &[],
    oneshots: &[],
    commands: &[
        super::typed::blocking::<crate::faces::screens::ScreenOpenCmd>(
            "开一块屏（缺开屏要的程序当场拒）",
        )
        .action(),
        super::typed::blocking::<crate::faces::screens::ScreenCloseCmd>("关一块屏").target(),
        super::typed::blocking::<crate::faces::screens::ScreenListCmd>("本机存活的屏幕").reads(),
        super::typed::blocking::<crate::faces::screens::ScreenLaunchCmd>(
            "在屏上起一个程序（经一个托管终端）",
        )
        .action(),
        super::typed::blocking::<crate::faces::screens::ScreenLookCmd>(
            "这块屏此刻的样子：整屏截图的路径 · 有没有人接手 · 控件清单（编号给 screen-act）",
        )
        .reads(),
        super::typed::blocking::<crate::faces::screens::ScreenShotCmd>(
            "截取一张图（可指定区域），返回路径；可投递给该屏幕的所属会话",
        )
        .reads(),
        super::typed::blocking::<crate::faces::screens::ScreenActCmd>(
            "点 · 拖 · 滚 · 按键 · 打字，可按 screen-look 的编号点（有人接手时不送）",
        )
        .action(),
        super::typed::blocking::<crate::faces::screens::ScreenWaitCmd>("等画面不再变 · 等像这张图")
            .reads(),
        super::typed::blocking::<crate::faces::screens::ScreenHandsCmd>(
            "人在这块屏上录下的几份（steps.json · sop.md 的路径）",
        )
        .reads(),
        super::typed::blocking::<crate::faces::screens::ScreenReplayCmd>(
            "按用户录制的步骤回放，找不到目标时停在当前步骤",
        )
        .action(),
        super::typed::blocking::<crate::faces::screens::task_face::ScreenTaskCmd>(
            "给该屏幕的操作者会话派发一项任务，返回回执编号",
        )
        .action(),
        super::typed::blocking::<crate::faces::screens::task_face::ScreenTaskDoneCmd>(
            "操作者回报一项任务：结论 · 步骤 · 截图写入该任务的目录，并投递回发起的会话",
        )
        .target(),
        super::typed::blocking::<crate::faces::screens::AndroidShotCmd>(
            "安卓屏：设备截图，回路径与宽高",
        )
        .reads(),
        super::typed::blocking::<crate::faces::screens::AndroidTapCmd>(
            "安卓屏：在设备像素点一下（有人接手时不送）",
        )
        .action(),
        super::typed::blocking::<crate::faces::screens::AndroidTypeCmd>(
            "安卓屏：打一段可打印 ASCII（有人接手时不送）",
        )
        .action(),
        super::typed::blocking::<crate::faces::screens::AndroidTreeCmd>("安卓屏：读控件树").reads(),
    ],
};

/// 本功能那几份 agent skill 各归哪几条帧命令（别的功能登的命令归进本功能的 skill 也写在这里），接着本功能登的不进任何 skill 的那几条。
/// 登记处的去处表 `AUDIENCE` 照 `FEATURES` 的先后把各功能这一份拼平；一条命令在全表里恰好一行（`skill_map_tests` 钉）。
const AUDIENCE: &[crate::wire::spec::AudienceRow] = &[(
    super::Audience::Skill(crate::faces::screens::skill::SCREENS.name),
    &[
        "screen-open",
        "screen-close",
        "screen-list",
        "screen-launch",
        "screen-look",
        "screen-shot",
        "screen-act",
        "screen-wait",
        "screen-hands",
        "screen-replay",
        "screen-task",
        "screen-task-done",
        "android-shot",
        "android-tap",
        "android-type",
        "android-tree",
    ],
)];

/// 本功能不带命令卡片段的那几份 skill（名 · 为什么）：归它们的命令照它们自己那一套写。
const CARDLESS: &[(&str, &str)] = &[(
    crate::faces::screens::skill::SCREENS.name,
    "一套看 · 点 · 等的做法，命令随步骤写",
)];
