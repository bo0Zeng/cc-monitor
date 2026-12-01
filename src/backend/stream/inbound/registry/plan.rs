//! 命令表 · 计划：读面 `plan-list` · `plan-read` · `plan-cell-view`（planned-build 的工作区 · 仓库 · 一个节点的 agent 视角；只读）；
//! 反查 `plan-files`（文件窗口：目录里每份文件归哪一格）；代敲 `plan-command`（以人的身份跑 pb 的 `continue` · `pause` · `adopt` · `render` · `repo`；写盘的是 pb）；
//! 新计划框 `plan-new`（能选的领域 · 落在哪 · 要敲的那一行；只起 `pb dump --domains`）；
//! 校验 `plan-pb-check`（一个路径能不能当 pb 用）；认消息里的编号 `plan-refs`（认编号交 pb 的 `dump --refs`）；
//! 审面 `plan-ack` · `plan-unack` · `plan-return`（认可与退回记在后端自己的 `~/.cc-monitor/plan-review.json`，计划仓一个字节不写）；
//! 问图 `plan-ask`（拼开口那句 · 问图用的别名同记在那一份）。

use crate::wire::spec::Feature;
use crate::wire::Topic;

pub(super) const FEATURE: Feature = Feature {
    name: "plan",
    tier: crate::wire::spec::Tier::Optional,
    needs: &["accounts", super::sessions::FEATURE.name],
    start: &[],
    touches: &[],
    record_cells: None,
    need_items: Some(crate::faces::plan::plan_face::need_slices),
    relay_tap: None,
    title: Some(|| copy_core::copy_text("plan.page.title", &[])),
    summary: "planned-build 的计划：读图 · 认领 · 交回 · 跑 pb 的命令",
    skills: &[crate::faces::plan::skill::PLAN],
    audience: AUDIENCE,
    cardless: &[],
    hosted: None,
    flows: &[],
    topics: &[Topic::Plan],
    products: &[],
    oneshots: &[],
    commands: &[
    // 读面三条都在阻塞档：起一次 pb（研究盘 252 格 1.1 秒），开跑之后打不断 ⇒ `cancel` 命中时回 `not_cancellable`。
    super::typed::blocking::<crate::faces::plan::plan_face::PlanListCmd>(
        "本机的 pb 工作区与分片（目录 ＝ 存活会话的工作目录 ∪ `dirs`，pb 自行向上查找工作区）",
    ).reads()
    // 开计划页那两问：起 pb 的总期限，发起方放手了 pb 跟着收（超时照读不成那一路写进回包 / 那一句）。
    .capped(crate::faces::plan::plan_face::PLAN_READ_CAP),
    super::typed::blocking::<crate::faces::plan::plan_face::PlanReadCmd>(
        "一个工作区的成品（几个仓库的图 · 状态 · 权力范围 · 校验；负责人与 signer 对到会话；不带 agent_view）",
    ).reads()
    .capped(crate::faces::plan::plan_face::PLAN_READ_CAP),
    super::typed::blocking::<crate::faces::plan::plan_face::PlanCellViewCmd>(
        "一个节点的 agent 视角（agent 位于该节点时 pb 输出给它的内容，原样返回；点击时才运行 `pb dump --node`）",
    ).reads(),
    // 代敲也在阻塞档：起一次 pb（`render` 要画整张图）。写盘的是 pb（工作区配置 · 系统临时目录里那一页），本族不写。
    super::typed::blocking::<crate::faces::plan::plan_face::PlanCommandCmd>(
        "以用户身份代为运行 pb 命令：`continue` · `pause`（开关自动继续，作用于整个工作区）· `adopt`（接管 `slice` 指定的仓库，若不是当前仓库则先切换）· `render`（pb 把整张图写入系统临时目录，返回页面路径）· `repo`（在 `workspace` 目录登记 `path` 指定的分片，带 `domain`；与已有分片冲突时只按名称切换）；调用方带有 agent 身份时不代为运行用户命令",
    ).action(),
    // 新计划框：起一次 `pb dump --domains`（只读、不写盘）⇒ 阻塞档。
    super::typed::blocking::<crate::faces::plan::plan_face::PlanNewCmd>(
        "新建计划对话框所需的信息：该目录可选的领域（`pb dump --domains`）· pb 向上找到的工作区 · 仓库位置 · 路径最后一段冲突的分片 · 要运行的 `pb repo …` 命令；pb 不可用 · 版本过旧写在响应中",
    ).reads(),
    super::typed::blocking::<crate::faces::plan::plan_face::PlanPbCheckCmd>(
        "检查一个路径能否作为 pb 使用（入口存在 · 可以启动），返回供人阅读的说明；在设置中保存 pb 路径前调用",
    ).reads(),
    // 反查只读本子里那一份（不起 pb），照样放阻塞档（读认可那份小文件）。
    super::typed::blocking::<crate::faces::plan::plan_face::PlanFilesCmd>(
        "文件窗口反查：该目录属于哪个分片的仓库、每个文件归属哪个节点（只查已读取过的工作区，不启动 pb）",
    ).reads(),
    // 认消息里的编号：认片只读本子（不起 pb），认出了起一次 `pb dump --refs`（正文经标准输入）⇒ 阻塞档。
    super::typed::blocking::<crate::faces::plan::plan_face::PlanRefsCmd>(
        "会话消息中提到的计划节点：按会话认领的块（否则按工作目录所在的分片）确定分片，把几段正文一次传给 pb 的 `dump --refs`，返回每段中的引用位置（UTF-16 下标 ＋ 编号后面的标题）；无法确定分片 · pb 不可用时每段为空",
    ).reads(),
    // 审面三条也在阻塞档：认可读—改—写后端自己那份小文件（跨进程锁）；退回现读一次计划（起 pb）再投进那条会话的输入队（写自家状态）。
    super::typed::blocking::<crate::faces::plan::plan_review_face::PlanAckCmd>(
        "认可一条待审阅项（只记录在 cc-monitor；键带条目版本，版本变化后该项重新出现）；推送一帧 `changed {plan}`，带新的计数",
    ).target(),
    super::typed::blocking::<crate::faces::plan::plan_review_face::PlanUnackCmd>(
        "取消一条认可（不存在也不报错）；推送一帧 `changed {plan}`，带新的计数",
    ).target(),
    super::typed::blocking::<crate::faces::plan::plan_return_face::PlanReturnCmd>(
        "把用户的话投递给负责该节点的会话：后端拼成「人 · {编号} {标题}：{原话}」；无法识别会话时只提供复制，会话已结束时只提供复制或（`resume`）照常投递（投递时在本机恢复该会话），可投递时放入其输入队列；入队后记录一条已退回",
    ).keyed("key"),
    // 问图开框前那一问也在阻塞档：手上没有那一份计划 ⇒ 起 pb；读这台的配置文件；记问图用的别名写自家状态。
    super::typed::blocking::<crate::faces::plan::plan_ask_face::PlanAskCmd>(
        "打开「问图」对话框前的查询：后端拼好开头一句（别名对应的句子 ＋「看 {编号}「{标题}」：」），别名默认选中本机记录的问图用别名；传入别名时将其记录为问图用别名",
    ).target(),
    ],
};

/// 本功能那几份 agent skill 各归哪几条帧命令（别的功能登的命令归进本功能的 skill 也写在这里），接着本功能登的不进任何 skill 的那几条。
/// 登记处的去处表 `AUDIENCE` 照 `FEATURES` 的先后把各功能这一份拼平；一条命令在全表里恰好一行（`skill_map_tests` 钉）。
const AUDIENCE: &[crate::wire::spec::AudienceRow] = &[
    (
        super::Audience::Skill(crate::faces::plan::skill::PLAN.name),
        &[
            "plan-list",
            "plan-read",
            "plan-cell-view",
            "plan-command",
            "plan-ack",
            "plan-unack",
            "plan-return",
        ],
    ),
    (
        super::Audience::NoSkill,
        &[
            "plan-new",
            "plan-pb-check",
            "plan-files",
            "plan-refs",
            "plan-ask",
        ],
    ),
];
