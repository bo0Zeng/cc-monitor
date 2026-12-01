//! 命令表 · 账号：`accounts-*` · `apikey-*` · `quota-read` · `quota-probe` · `quota-warm` · `rotation-*` · `login-*`。

use crate::wire::spec::{Feature, Product};
use crate::wire::Topic;

pub(super) const FEATURE: Feature = Feature {
    name: "accounts",
    tier: crate::wire::spec::Tier::Core,
    needs: &["files", "machines", super::sessions::FEATURE.name],
    start: &[
        // 轮换账本是读得懂的旧版 ⇒ 写回成这一版一次（原文留 `.v<N>`；升级只此一处，读不变成写）。
        crate::wire::spec::StartSpec {
            name: "rotation-upgrade",
            run: |own| {
                if let Err(e) = crate::accounts::rotation::upgrade_on_start(own) {
                    tracing::warn!("[rotation] 起来时写回轮换账本没成：{}", e.logged());
                }
            },
        },
        // 只差「看见时刻」的软改动只记内存（轮换账本 · 额度账）：正常退出时各落一次，登进写回器的退出口（冲刷第一段）。
        crate::wire::spec::StartSpec {
            name: "seen-flush",
            run: |own| {
                crate::accounts::rotation::flush_touches_at_exit(own);
                crate::accounts::quota::ledger::flush_seen_at_exit(own);
            },
        },
        // 这台账号库里各号共用的用户级 MCP：盯各号的配置文件，一有动静同步一趟。
        //   配置文件与共享集合写经 `inbound::LocalFiles`（与帧命令同一扇门）；凭据文件经 `own` 铸的窄句柄写。
        crate::wire::spec::StartSpec {
            name: "mcp-share-watch",
            run: |own| {
                crate::accounts::manage::mcp_share_watch::start(
                    &super::super::LocalFiles,
                    own.clone(),
                )
            },
        },
    ],
    touches: &[],
    record_cells: None,
    need_items: None,
    relay_tap: None,
    title: Some(|| copy_core::copy_text("beProfile.slot.account", &[])),
    summary: "多个账号：账号与登录、额度记录与额度窗口激活、轮换策略、中继",
    // 写轮换策略 · 让各号的 5 小时窗口早点开始计时。
    skills: &[crate::faces::accounts::skill::ROTATION, crate::faces::accounts::skill::QUOTA],
    audience: AUDIENCE,
    cardless: CARDLESS,
    hosted: None,
    flows: &[],
    topics: &[
        Topic::Accounts,
        Topic::Quota,
        Topic::Rotation,
        Topic::RotationStrategies,
        Topic::Login,
    ],
    // 额度账（`quota-read`）：手机照每号写好的几行 · 5h 那一格 · 开窗那一句与号名表读。
    // 轮换那一份（`rotation-view`）：设置页 · 会话 · 池子三形同一件，样本照线上形写（`cells_catalog::from_wire`）。
    products: &[
        Product {
            name: "quota_read",
            tags: &[],
            specimens: crate::faces::accounts::quota::quota_read::specimens,
        },
        Product {
            name: "rotation_view",
            tags: &[],
            specimens: crate::faces::accounts::rotation::rotation_view_face::specimens,
        },
    ],
    oneshots: &[],
    commands: &[
    super::typed::blocking::<crate::faces::accounts::rotation::rotation_face::QuotaReadCmd>("本机的额度记录").reads()
        .places(&[("", "quota_read")]),
    // 用某个号查一次额度（帧面宿主 `faces/accounts/quota/quota_probe_face.rs`）：起官方客户端、等它 ⇒ 阻塞档，总期限写在登记行上（`.capped`）。
    super::typed::blocking::<crate::faces::accounts::quota::quota_probe_face::QuotaProbe>(
        "用指定账号查询一次额度",
    ).action()
    .capped(crate::faces::accounts::quota::quota_probe_face::PROBE_CAP),
    // 用某个号发一句、让它的 5 小时窗开始计时（宿主 `accounts/quota/warm.rs`，与轮换判完开窗同一处）：等那一发说完 ⇒ 阻塞档，带总期限。
    super::typed::blocking::<crate::accounts::quota::warm::QuotaWarm>("激活一个账号的额度窗口").action()
        .capped(crate::accounts::quota::warm::WARM_CAP)
        .stream_only(
            "「同一个号 15 分钟只发成一次（没发成的不占）」那一本只住常驻进程的内存（轮换判完开窗也记在那里）；一次性进程每次是新的一本，答的 `sent` 是假话、还会重发。",
        ),
    // 轮换第五版：每个号此刻的事实（typed）。只读。
    super::typed::blocking::<crate::faces::accounts::rotation::rotation_facts_face::RotationFacts>(
        "每个账号当前的状态信息",
    ).reads(),
    // 会话的号那一份成品（帧面宿主 `faces/accounts/session_account_face.rs`）：一台一问、问几条回几份；状态栏按钮 · 号徽章 · 手机照画。只读。
    super::typed::blocking::<crate::faces::accounts::session_account_face::SessionAccountCmd>(
        "本机若干会话所用的账号",
    ).reads(),
    // 轮换第五版：拿一份策略原文照此刻的事实判一次、往后推演，不写盘不换号（skill 试跑 · 测试台）。
    super::typed::blocking::<crate::faces::accounts::rotation::rotation_try_face::RotationTry>(
        "试跑一份策略",
    ).reads(),
    // 轮换第五版：读 —— 策略目录 · 界面四块要的全部。
    super::typed::blocking::<crate::faces::accounts::rotation::rotation_view_face::RotationStrategies>(
        "策略目录",
    ).reads(),
    super::typed::blocking::<crate::faces::accounts::rotation::rotation_view_face::RotationView>(
        "一个会话 · 一份策略 · 本机某类 agent 账号池当前的轮换状态",
    ).reads()
    .places(&[("", "rotation_view")]),
    // 写 —— 设置 · 这台用哪份 · 会话进哪个池子 · 会话侧的临时动作 · 现在用 · 策略文件加 / 复制 / 改名 / 删 · 设时区 · 重写。
    super::typed::blocking::<crate::faces::accounts::rotation::rotation_edit_face::RotationSettings>("改一份策略的设置").cas("ifRev"),
    super::typed::blocking::<crate::faces::accounts::rotation::rotation_edit_face::RotationPlan>("本机使用的策略").target(),
    super::typed::blocking::<crate::faces::accounts::rotation::rotation_edit_face::RotationJoin>("会话进哪个池子").target(),
    super::typed::blocking::<crate::faces::accounts::rotation::rotation_act_face::RotationTemp>("会话侧的临时动作").target(),
    super::typed::blocking::<crate::faces::accounts::rotation::rotation_act_face::RotationUseNow>("立即使用该账号").target(),
    super::typed::blocking::<crate::faces::accounts::rotation::rotation_edit_face::RotationStrategyAdd>("加一份策略").action(),
    super::typed::blocking::<crate::faces::accounts::rotation::rotation_edit_face::RotationStrategyCopy>("复制一份策略").action(),
    super::typed::blocking::<crate::faces::accounts::rotation::rotation_edit_face::RotationStrategyRename>("重命名策略").cas("ifRev"),
    super::typed::blocking::<crate::faces::accounts::rotation::rotation_edit_face::RotationStrategyDelete>("删一份策略").target(),
    super::typed::blocking::<crate::faces::accounts::rotation::rotation_edit_face::RotationStrategyTz>("给策略设时区").cas("ifRev"),
    // 旧的 ctx 写法那几份：照编辑器此刻那一份换掉说明与代码，设置值 · 时区原样留（界面那颗按钮 · 装新版时主会话调）。
    super::typed::blocking::<crate::faces::accounts::rotation::rotation_edit_face::RotationStrategyRewrite>(
        "照编辑器重写一份策略",
    ).cas("ifRev"),
    // **上游选择**那份凭据文件在**这台机器上**的读写口 —— 上游选择自己的状态，
    //   不是用户文件（判清全文）⇒ 写经 `Own`（启动时造、经分派递进来），
    //   **只从这里一扇门进来**。远端账号页配的 key 从此落在会话跑的那台机器上。
    //   ⚠ 明文只在 `apikey-key-set` 的 `args.key` 里（帧面：长连接入方向；派生 CLI 面：stdin），
    //     **不进 argv / env / 日志**；两条的应答都只有掩码。
    //   ⚠ 两条都在阻塞档：同步文件 I/O，开跑之后打不断。
    //   ⚠ 它们**不起中转**、中转那几条也**不碰凭据**（「账号就账号, 中转就中转」）。
    super::typed::blocking::<crate::faces::accounts::accounts_face::ApikeyKeySet>(
        "为一个账号写入 key，写入后读回",
    ).target(),
    // 出成品：`{meta, accounts, notice}`，并上这台机器自己那份 apikey 表；`agent` 随请求带（必填）。
    super::typed::blocking::<crate::faces::sessions::record::read_face::AccountsListCmd>("账号清单").reads().stream_only(
        "每个号的徽章（API key 号「经中转 / 中转未运行」）读本进程的监听状态；一次性进程里没有中转，只能说「中转未运行」—— 那是假话。",
    ),
    // 停 / 重启 / 更新 / 卸载一台的 cc-monitor 之前会打断什么：界面只问本机后端这一条，别的台那一份由它经那台的常驻流问到、
    //   并好再答（`read_face::interrupts_hub`）⇒ 异步档（这台自己那一份读 pidfile，在阻塞池里出）。只读。
    super::typed::asynchronous::<crate::faces::sessions::record::read_face::MachineInterrupts>(
        "停 / 重启 / 更新 / 卸载一台的 cc-monitor 之前，会打断什么",
    ).reads(),
    // 改账号库的那几条（typed：入参 · 成品 · 码表都从 `cmd_wire::accounts` 与 `faces::accounts::accounts_face` 的类型来）：本体 `accounts/manage/`，
    //   帧面宿主 `faces/accounts/accounts_face.rs`（建 API 号写 key · 账号表变了改配置文件、重生成别名）。
    //   写经这台的文件管理面（[`LocalFiles`]）与分派那一层递的写句柄（key 表）；同步文件 I/O ⇒ 阻塞档。`accounts-verify` 只读；`accounts-login-cmd` 只读。
    super::typed::blocking::<crate::faces::accounts::accounts_face::AccountsInit>("新建账号库").action(),
    super::typed::blocking::<crate::faces::accounts::accounts_face::AccountsAdd>("新建一个账号").action(),
    super::typed::blocking::<crate::faces::accounts::accounts_face::AccountsRemove>("删除一个账号").target(),
    super::typed::blocking::<crate::faces::accounts::accounts_face::AccountsSetDefault>("设置默认账号").target(),
    super::typed::blocking::<crate::faces::accounts::accounts_face::AccountsRepair>("修复账号库（幂等）").target(),
    super::typed::blocking::<crate::faces::accounts::accounts_face::AccountsRollback>("按一份备份还原").cas("backup"),
    super::typed::blocking::<crate::faces::accounts::accounts_face::AccountsVerify>("校验账号库").reads(),
    super::typed::blocking::<crate::faces::accounts::accounts_face::AccountsLoginCmd>("在终端中登录一个账号的命令行").reads(),
    // 各号共用的用户级 MCP（本体 `accounts/manage/mcp_share_exec.rs`）：读各号的配置文件、只改那一个键、写回共享集合 ⇒ 阻塞档。
    //   成品只有名字与号名，不带定义里的任何值。
    super::typed::blocking::<crate::faces::accounts::accounts_face::AccountsMcpRead>("本机各账号共用的用户级 MCP 当前状态").reads(),
    super::typed::blocking::<crate::faces::accounts::accounts_face::AccountsMcpRemove>("从各账号共用的用户级 MCP 中删除一项").target(),
    super::typed::blocking::<crate::faces::accounts::accounts_face::AccountsMcpPick>("两边都修改过的条目使用哪个版本").target(),
    // 停 / 开各号之间的同步（只改共享集合那份文件里那一格；开回来那一刻同步一趟）。
    super::typed::blocking::<crate::faces::accounts::accounts_face::AccountsMcpSync>("停止 / 开启各账号之间的用户级 MCP 同步（定义与登录共用一个开关）").target(),
    // 在 app 里登录一个号 · 一个号里的一个 MCP 服务器（本体 `accounts/sign_in.rs`，帧面宿主 `faces/accounts/login_face.rs`）：核心起那一家的登录子命令、转链接、递码，
    //   令牌那一家自己写。`login-start` 要跟着发起它的那条连接走（连接断了作业就收）⇒ 硬臂（`dispatch` 带本连接的号调它）；
    //   作业自己收了（本机浏览器回调登完 · 那一家先退了）推一帧 `changed {login, key: 作业号}` 给那条连接。
    super::typed::frame_blocking::<crate::faces::accounts::login_face::LoginStart>(
        "在 app 中登录一个账号，或账号中的一个 MCP 服务器：启动该 agent 的登录子命令，返回登录链接（本连接断开时作业结束）",
    ).action(),
    super::typed::blocking::<crate::faces::accounts::login_face::LoginFinish>(
        "把粘贴回来的内容（登录页上的代码 · 浏览器回跳的地址）传给对应的登录作业，并等待该 agent 完成登录",
    ).action()
    .stream_only(
        "它找的登录作业住常驻进程那一份作业表里；一次性进程里那张表是空的，只能答「没有这份作业」—— 那是假话。",
    ),
    // 退出 · 问状态：跑那一家声明的那一条（本体 `accounts::sign_in::{sign_out, status}`）；没声明的家答「不支持」。
    super::typed::blocking::<crate::faces::accounts::login_face::LoginOut>("退出一个账号的登录（运行该 agent 声明的退出命令）").target(),
    super::typed::blocking::<crate::faces::accounts::login_face::LoginStatus>("查询一个账号是否已登录（运行该 agent 声明的状态命令）").reads(),
    super::typed::blocking::<crate::faces::accounts::login_face::LoginCancel>(
        "收一份登录作业",
    ).target()
    .stream_only(
        "它收的登录作业住常驻进程那一份作业表里；一次性进程里那张表是空的，只能答「本来就没有」—— 那是假话。",
    ),
    ],
};

/// 本功能那几份 agent skill 各归哪几条帧命令（别的功能登的命令归进本功能的 skill 也写在这里），接着本功能登的不进任何 skill 的那几条。
/// 登记处的去处表 `AUDIENCE` 照 `FEATURES` 的先后把各功能这一份拼平；一条命令在全表里恰好一行（`skill_map_tests` 钉）。
const AUDIENCE: &[crate::wire::spec::AudienceRow] = &[
    (
        super::Audience::Skill(crate::faces::accounts::skill::QUOTA.name),
        &[
            "quota-read",
            "quota-probe",
            "quota-warm",
            "rotation-facts",
            "rotation-view",
            "rotation-use-now",
            "accounts-list",
            "accounts-init",
            "accounts-add",
            "accounts-remove",
            "accounts-set-default",
            "accounts-repair",
            "accounts-rollback",
            "accounts-verify",
            "accounts-login-cmd",
            "login-out",
            "login-status",
        ],
    ),
    (
        super::Audience::Skill(crate::faces::accounts::skill::ROTATION.name),
        &[
            "rotation-try",
            "rotation-strategies",
            "rotation-settings",
            "rotation-plan",
            "rotation-join",
            "rotation-temp",
            "rotation-strategy-add",
            "rotation-strategy-copy",
            "rotation-strategy-rename",
            "rotation-strategy-delete",
            "rotation-strategy-tz",
            "rotation-strategy-rewrite",
        ],
    ),
    (
        super::Audience::NoSkill,
        &[
            "apikey-key-set",
            "login-start",
            "login-finish",
            "login-cancel",
        ],
    ),
];

/// 本功能不带命令卡片段的那几份 skill（名 · 为什么）：归它们的命令照它们自己那一套写。
const CARDLESS: &[(&str, &str)] = &[(
    crate::faces::accounts::skill::ROTATION.name,
    "命令段照 `rotation-*` 选（带入参的 TS 声明），写策略要看全形",
)];
