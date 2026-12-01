//! 命令表 · 机器：`ssh-*` · `remote-*` · `deploy-*` · `resident-*` · `place-verdict` · `drift-report` · `authorized-keys-add` · `pubkey-push` · `backend-log` · `exit-policy-*` · `forward-*` · `ccm-*` · `data-report` · `first-run` · `last-seen-*` · `chores-*` · `agent-home-check` · `own-io`。

use crate::wire::spec::Feature;
use crate::wire::Topic;

pub(super) const FEATURE: Feature = Feature {
    name: "machines",
    tier: crate::wire::spec::Tier::Core,
    needs: &["accounts", "bus", super::sessions::FEATURE.name],
    start: &[],
    touches: &[],
    record_cells: None,
    need_items: None,
    relay_tap: None,
    title: Some(|| copy_core::copy_text("detail.label.machine", &[])),
    summary: "机器：添加机器、连接远程机器、安装 · 卸载后端、后台服务、cc-monitor 在各机器上写入过的文件",
    skills: &[crate::faces::machines::skill::MACHINES],
    audience: AUDIENCE,
    cardless: &[],
    // 小中继 `ccm -- --resident-attach`（远端那台 ssh 进来对拷）：连这台家里常驻后端的套接字，stdin → 套接字、套接字 → stdout 原样对拷，
    // 任一边断就退；断开 ⇒ stdout 一行 `{attach:"refused", reason: absent|unreachable}`、退出 2。只搬字节 ⇒ 托管进程那一形（单线程运行时）。
    hosted: Some(crate::wire::spec::HostedForm {
        args: crate::control::machines::resident::attach_args,
        run: crate::control::machines::resident::attach_hosted,
        gap: None,
    }),
    flows: &[],
    topics: &[Topic::Machines, Topic::Machine, Topic::Empty],
    // 「文件与数据」那一份（`data-report`）。
    products: &[crate::wire::spec::Product {
        name: "data_report",
        tags: &[],
        specimens: crate::faces::machines::footprint::footprint_report_face::specimens,
    }],
    // 远端常驻后端的起 · 找 · 问 · 停（`control/machines/resident.rs` 头注）。
    oneshots: &[
        (
            "--resident-call",
            "[--stdin-line] --within-ms <毫秒> [--tz <IANA 名>]",
            "向本机的后台服务发送一条帧命令（stdin 一行 `{cmd, args}`）：连接套接字、握手（关注列表为空）、发送请求、等待对应的响应，向 stdout 输出一行响应，退出码 0；后台服务返回失败时向 stderr 输出一行其失败信封，退出码 2；无服务监听时返回 `resident_absent`（不启动临时进程替代）；`--within-ms` 必填（等待时长由发起方决定，缺少时返回 `bad_args`），超时未响应时返回 `timed_out`",
            |c| Box::pin(crate::control::machines::resident::call(&c.args[1..], c.tz)),
        ),
        (
            relay_route_core::RESIDENT_ENSURE,
            "[--replace]",
            "确保本机的后台服务正在监听：已在监听时返回 `{pid, replaced: false}`（pid 是套接字对端）；未在监听时启动一个分离的自身实例并返回 `{pid, replaced}`；`--replace` 仅在监听中的实例版本比自身旧时才停止并重新启动（只升级不降级）",
            |c| {
                Box::pin(async move {
                    crate::control::machines::resident::ensure(&c.args[1..], c.own)
                })
            },
        ),
        (
            relay_route_core::RESIDENT_STOP,
            "[--grace <秒>]",
            "停止本机的后台服务：查询套接字的监听者 → SIGTERM → 宽限期（默认 35 秒）→ SIGKILL；返回 `{stopped: graceful|killed|not_running, pid, said}`（said 是已生成的说明文字，桌面端与界面原样显示）",
            |c| {
                Box::pin(async move {
                    crate::control::machines::resident::run_stop(&c.args[1..], c.own)
                })
            },
        ),
    ],
    commands: &[
    // **别名预览**（「生成器旁边显示这条别名实际会执行什么，是真验证，
    //   不是前端拼串」）：与 `ccm --print` 同一个计划函数，环境是「这台机器家目录里的一个新终端」。
    //   只读（不起进程、不写盘），阻塞档（读账号库 manifest ＋ 问会话快照）。
    super::typed::blocking::<crate::faces::sessions::launch::profiles_face::CcmPrint>("一条别名实际会执行什么").reads(),
    // **这台的 `ccm` 会哪些 ＋ 终端里敲它走到哪**：`ccm` 就是这台后端本身；那一格起一次登录 shell 问 `PATH`
    //   （在 `spawn_blocking` 里等，异步档 ⇒ 撤得动：撤了不等它，那个 shell 到期限自己收）。
    super::typed::asynchronous::<crate::control::sessions::launch::ccm::CcmProbe>(
        "本机的 `ccm` 支持哪些命令、在终端中运行它时实际调用的路径",
    ).reads(),
    // **用户级 `PATH` 那一格**（只 Windows）：`{op: read|add|remove}` → 做完现问的状态 ＋ 那一句 ＋ 那段命令（起 PowerShell ⇒ 阻塞档）。
    super::typed::blocking::<crate::control::sessions::launch::ccm::user_path::CcmUserPath>(
        "`ccm` 所在目录是否在用户级 `PATH` 中 · 添加 · 移除",
    ).target(),
    // **给那台装 / 升级后端**：`{dial, slots, machine}` → `{action, said, build, os, ack}`；每走一步记进那台的状态成品（推 `changed {machine}`）。
    //   本体 `control/machines/deploy_plan.rs`（编排住 `deploy` crate，手机同一份）。
    super::typed::asynchronous::<crate::control::machines::deploy_plan::DeployInstall>("在目标机器上安装 / 升级后端").target()
        .ui_only(
            "给远端装后端是 monitor 部署预检与机器页［更新］那一步；手机直接调 `deploy` crate、不经命令，终端里敲 `ccm` 的人不在这条路上。",
        ),
    // **卸那台的后端**：入参同上 → `{removed, said}`（传一份暂存件、由它删落点那一份；拨号 · 等远端 ⇒ 异步档）。
    super::typed::asynchronous::<crate::control::machines::deploy_plan::DeployUninstall>("卸载目标机器的后端").target()
        .ui_only(
            "卸远端后端是机器页［卸载后端］那一步（与装同一条路：传一份暂存件、由它删）；终端里敲 `ccm` 的人不在这条路上。",
        ),
    // **那台远端此刻的状态**：机器表里每台的成品（`machine-read`）。那台的常驻流归本后端（`control/feeds.rs`），每一轮自己记；
    //   判定在 `deploy::machine`，表在 `control/machine_state.rs`（进程里的状态 ⇒ 只在流上答）。
    super::typed::blocking::<crate::control::machine_state::MachineReadCmd>(
        "机器表里每台此刻的状态",
    ).reads()
    .stream_only(
        "它读的是常驻进程那一张机器状态表；一次性进程里那张表是空的，只能答每台「还没有结论」—— 那是假话。",
    ),
    // **命令面板打机器名**（`control/machines/machine_menu.rs`）：认那台 · 那台能做的几样（头是上面那份成品）。只读机器表与 `~/.ssh/config` ⇒ 阻塞档。
    super::typed::blocking::<crate::control::machines::machine_menu::MachineFindCmd>(
        "打的字是不是恰好一台（名字 · 本机 · ssh 配置的 Host · 名字后跟第几条）",
    ).reads(),
    super::typed::blocking::<crate::control::machines::machine_menu::MachineMenuCmd>(
        "目标机器当前可执行的操作（打开终端 · 新建会话 · 文件 · 机器状态 · 加入机器表）",
    ).reads()
    .stream_only(
        "它的头是常驻进程那张机器状态表里那台的成品；一次性进程里那张表是空的，只能当场答「状态不明」—— 那是假话。",
    ),
    // **机器页「起」·［重试］/「停」**：那台的常驻流住本后端 ⇒ 叫醒它 / 先停它、再在那台跑 `--resident-stop`（拨号 ⇒ 异步档）。
    super::typed::asynchronous::<crate::control::feeds::MachineWake>(
        "唤醒目标机器的长连接（解除暂停，断开时立即重连）",
    ).target()
    .stream_only(
        "它叫醒的是常驻进程手上那台的常驻流；一次性进程里一条都没有，只能当场答「叫醒了」—— 那是假话。",
    ),
    super::typed::asynchronous::<crate::control::feeds::MachineStop>(
        "先停止目标机器的长连接，再停止目标机器的后台服务",
    ).target()
    .stream_only(
        "它先停常驻进程手上那台的常驻流、再停那台：一次性进程里没有那一条，停完那台转眼又被常驻进程那一条 ensure 起来。",
    ),
    // **本机那一份放不放**：`{dest, machine}` → `{action: place|keep, why}`（只读落点那一个文件 ⇒ 阻塞档）。
    //   monitor 放本机后端之前还没有常驻后端 ⇒ 跑手上那份字节的 CLI 面问它（`--place-verdict`）。本体 `control/machines/deploy_plan.rs::answer_place`。
    super::typed::blocking::<crate::control::machines::deploy_plan::PlaceVerdict>("是否放置本机的二进制").reads(),
    // **公钥一键推送**（本机常驻后端答）：`{machine, saved?, jump?, pubKeyPath?}` → `{said}`（那一句后端写好）。
    //   一律问那台后端 `authorized-keys-add`（按名字照机器表找它）；问不到 ⇒ 没成，先装后端。本体 `control/machines/pubkey.rs`。
    super::typed::asynchronous::<crate::control::machines::pubkey::PubkeyPush>(
        "把本机公钥写入目标机器的 `authorized_keys`",
    ).target(),
    // **公钥写进这台的 `authorized_keys`**（被写那台答）：算经 `control/machines/pubkey.rs`，写经 [`LocalFiles`]（CAS ＋ 建父目录 ＋ 700 / 600）。
    super::typed::blocking::<crate::control::machines::pubkey::AuthorizedKeysAdd>(
        "把一行公钥合并进本机的 `authorized_keys`",
    ).target(),
    // **整套 ccm skill 装到这台**（扩展页 ccm 那一行经枢纽问被写那台；部署那一趟换进落点时也装同一套，不经命令）：`control/machines/ccm_skill.rs`；
    //   写经 [`LocalFiles`]，装记录写句柄由本门递进去（`Own` 由分派那一层递）。
    super::typed::blocking::<crate::control::machines::ccm_skill::CcmSkillStateCmd>(
        "安装整套 ccm skill 到本机前的预览",
    ).reads(),
    super::typed::blocking::<crate::control::machines::ccm_skill::CcmSkillInstallCmd>(
        "把本机二进制自带的整套 ccm skill 安装到本机",
    ).target(),
    // 「退出行为」那个值的两条命令 —— 值住**后端所在那台机器**
    //   （`~/.cc-monitor/backend.json`），前端要读要改都经这两条，**前端从不碰那个文件**。
    //   ⚠ 两条都在阻塞档：同步文件 I/O，开跑之后打不断 ⇒ `cancel` 命中回 `not_cancellable`。
    //   ⚠ `exit-policy-read` **没有错误码**：「读不出来」是一个**状态**（`state: "unreadable"` ＋ `reason`），
    //     不是一次失败 —— 调用方要的就是那一句「读不出来，按默认办」（`§3.3b ⑤`）。
    //   ⚠ CLI 面同样是派生的必然（`stream::cli::cli_exposed`），理由同 `files-create` 那一段（文件管理那一族开头）。
    super::typed::blocking::<crate::control::sessions::launch::exit_policy::ExitPolicyRead>(
        "读取「退出行为」的值（该值保存在后端所在的机器上）",
    ).reads(),
    super::typed::blocking::<crate::control::sessions::launch::exit_policy::ExitPolicySetCmd>(
        "写「退出行为」那个值，写完读回",
    ).target(),
    // 这台的偏好（`~/.cc-monitor/prefs.json`：启动命令 · 恢复进不进 tmux · 每号模型 · 上下文上限表）：住这台，前端只经这两条读写。
    super::typed::blocking::<crate::control::machine_prefs::PrefsRead>("读取本机的偏好设置").reads(),
    super::typed::blocking::<crate::control::machine_prefs::PrefsSetCmd>("修改本机的偏好设置，写入后读回").target(),
    // 插件按台开关（`~/.cc-monitor/features.json` 只记关了哪几个）：改了重启才生效；各台 × 各插件的成品。
    super::typed::blocking::<crate::control::machines::features::FeaturesSetCmd>(
        "修改本机关闭的插件（内核插件 · 正被依赖的插件拒绝关闭），重启后生效",
    ).target(),
    super::typed::blocking::<crate::faces::machines::features_face::FeaturesMatrixCmd>(
        "各机器 × 各插件：开启 · 关闭 · 缺少什么 · 被谁依赖",
    ).reads(),
    // 插件名单（`~/.cc-monitor/plugins.json`，独立进程的插件一行一个）：加时起一次那个程序要插件清单，名字照清单记。
    super::typed::blocking::<crate::control::machines::plugins::PluginsAddCmd>(
        "把一个独立程序加入本机的插件列表（查询一次它的插件清单；路径或名称冲突时拒绝）",
    ).action(),
    super::typed::blocking::<crate::control::machines::plugins::PluginsRemoveCmd>("从本机的插件列表中删除一项").target(),
    // 偏好页状态行那一格的预览：照这台最近起的那个托管终端现算（模板 · 字段表住 `host/managed/status.rs`）。
    super::typed::blocking::<crate::faces::sessions::terminals::status_line_face::StatusLinePreviewCmd>(
        "按本机当前的托管终端预览一条状态行模板",
    ).reads(),
    // 这一端的机器表（`~/.cc-monitor/machines.json`：连各台用的名字 · 地址 · 钥匙 · 跳板 · 连不连）：住拨号那一端，monitor 只经这几条读写。
    super::typed::blocking::<crate::control::machines::MachinesRead>("读取本端的机器表").reads(),
    super::typed::blocking::<crate::control::machines::MachinesTry>(
        "这组补丁若现在写入磁盘，机器表校验能否通过（不修改磁盘）",
    ).reads(),
    //   写的两条写这一端独有的 ④（机器表 · known_hosts）⇒ 只收本端：别台经小中继转来的不收。
    super::typed::blocking::<crate::control::machines::MachinesSetCmd>(
        "修改机器表（按键识别目标机器），写入后读回并推送 `changed {machines}`",
    ).cas("edits")
    .local_only(),
    super::typed::blocking::<crate::control::machines::HostKeysForget>(
        "忘掉一台记下的主机指纹，读回机器表、推 `changed {machines}`",
    ).target()
    .local_only(),
    // 这里原是 `relay-status` / `relay-ensure`（这台机器上脱离的 `--relay` 在不在 · 起一个）：
    //   中转只住常驻后端进程里（本机远端同形），那一族随回落一形删了。
    // 漂移账出成品（`read_face.rs` 那一臂 ＋ 注册表 `RecordFace.drift`）。纯内存读一把锁，不进阻塞档（同 `forward-list`）。
    super::typed::asynchronous::<crate::faces::sessions::record::read_face::DriftReportCmd>("本机后端的偏差记录").reads(),
    // 日志页「复制诊断信息」整段成品：壳交它自己的三样事实（版本号 · 日志文件 · config 顶层键），各台状态 · 构建 · 记录账条数
    //   由这里并（各台记录账经那台的常驻流问 `drift-report`，`read_face::drift_hub` 同时问、并好）⇒ 异步档。只读。
    super::typed::asynchronous::<crate::faces::machines::diagnostics_face::DiagnosticsReportCmd>(
        "日志页的诊断信息整段",
    ).reads(),
    // 端口转发的账住本机常驻后端（`dial/forwards.rs`；monitor 那三条 Tauri 命令退役）。
    //   起 = 真异步（查可达表 · 池里那条 SSH 上开 `use: forward` 链路 · 等 ack），`cancel` 能在 await 点打断；
    //   停 / 列 = 纯内存（一把锁），不进阻塞档。三条都只在流面上有意义（登记行上写 `.stream_only`）。
    super::typed::asynchronous::<crate::dial::forwards::ForwardStart>("起一条本地端口转发").action()
        .stream_only(
            "转发账住常驻那一个进程：一次性进程开出来的转发随进程退出就没了 —— 口放掉、账也没了，回的 `id` 是个死号。",
        ),
    // 〔「后端持有全部 SSH」〕测试连接：
    //   真异步（拨号 · 读 hello · 控制通道往返；本后端零定时器，期限归发起方），`cancel` 能在 await 点打断；短命探活、不进连接池。
    // 进度边拨边推（`probe` 帧，走本连接的应答通道）⇒ 帧面硬臂（`How::Frame`）：只在帧面，分派在 `dispatch` 那条硬臂。
    super::typed::frame::<crate::dial::probe::RemoteProbe>("测试连接").reads(),
    super::typed::asynchronous::<crate::dial::forwards::ForwardStop>("停一条转发").target().stream_only(
        "同 `forward-start`：转发账住常驻进程，一次性进程里的账恒空，只会回 `not_found`。",
    ),
    super::typed::asynchronous::<crate::dial::forwards::ForwardList>("列转发").reads().stream_only(
        "同 `forward-start`：转发账住常驻进程，一次性进程里的账恒空，只能答 `forwards: []` —— 那是假话。",
    ),
    super::typed::blocking::<crate::faces::sessions::record::read_face::BackendLog>("本机后端 stderr 诊断文件的末尾部分").reads(),
    // `~/.ssh/config` 的解读（`dial/ssh_config.rs`）：读一份文件 ／ 逐个起 `ssh -G`（只读配置、不建连接）并等它退出 ⇒ 阻塞档。
    super::typed::blocking::<crate::dial::ssh_config::SshConfigImport>("批量导入预览").reads()
        .capped(crate::dial::ssh_config::SSH_IMPORT_CAP),
    // 「文件与数据」那一份成品：这台的足迹（申报表 ＋ 判定都在 `footprint/`）按「改过你的文件 · 要装 · 有没有 tmux · 进角标几件」重排（`footprint/data.rs`）。
    //   本机那一栏 `client` 带 monitor 自己进程独有的几条事实（家目录 · PATH），`HostScope::Client` 那一族按它们解、这台 stat。
    //   只读，阻塞档；别名块的候选经文件管理面读。
    super::typed::blocking::<crate::faces::machines::footprint::footprint_report_face::DataReportCmd>(
        "「文件与数据」的视图数据",
    ).reads()
    .places(&[("", "data_report")]),
    // 首次运行「开始用 · 剩 N 步」那份数（`footprint/readiness.rs`）：三步各自由这台的事实打勾；机器表台数由问的那一方带上。只读，阻塞档。
    super::typed::blocking::<crate::faces::machines::footprint::first_run_face::FirstRunCmd>(
        "首次运行「开始用」三步各自打没打勾",
    ).reads(),
    // 离线那台的上次值（`footprint/last_seen.rs`）：本机后端替界面记下每台最近一次读成的账号清单 · 「文件与数据」那一份，
    //   断开时界面照它画「上次的」，跨重启还在。写后端自己的 `~/.cc-monitor/cache/last-seen.json`（锁里读—改—写、原子写）。阻塞档。
    super::typed::blocking::<crate::faces::machines::footprint::footprint_face::LastSeenReadCmd>("读取离线机器上次的值").reads(),
    super::typed::blocking::<crate::faces::machines::footprint::footprint_face::LastSeenWriteCmd>(
        "记录一台机器本次读取成功的结果（或清除该机器的记录）",
    ).target(),
    // 「待办」里界面记下的两样选择（不用了 / 还是要做 · 我自己贴 / 改回让 cc-monitor 接上）：写后端自己的 `~/.cc-monitor/chores.json`
    //   （`footprint/chores/marks.rs`，读—改—写在跨进程锁里、原子写）。一个用户文件都不写。阻塞档（同步文件 I/O）。
    super::typed::blocking::<crate::faces::machines::footprint::footprint_face::ChoresMarkCmd>(
        "记下「待办」里的一个选择",
    ).target(),
    // 几台的「文件与数据」与件数合成一份：这台自己问到各台的 `data-report`（别的台经 `--resident-call`，本机那一份在阻塞池里出）、
    //   件数相加再答 ⇒ 异步档（同 `sessions-needs-merge`）。
    super::typed::asynchronous::<crate::faces::machines::footprint::footprint_report_face::ChoresMergeCmd>(
        "向各机器查询「文件与数据」，合并文件计数",
    ).reads(),
    // 设置里换 agent 家目录存之前那一问：在不在 · 是不是目录 · 有没有那一家的记录树，回一个码（`footprint/agent_home_check.rs`）。只读，阻塞档（stat）。
    super::typed::blocking::<crate::faces::machines::footprint::footprint_face::AgentHomeCheckCmd>(
        "那个目录能不能当 agent 家目录",
    ).reads(),
    // 这台后端自家文件写了多少（存储层那张计量表，`platform/fs/meter.rs` → `footprint/own_io.rs`）：只在内存、从进程起来算，
    //   「文件与数据」那几行的两格照它填。只读，阻塞档（锁一下表）。
    super::typed::blocking::<crate::faces::machines::footprint::footprint_face::OwnIoCmd>(
        "本机后端自身文件的写入量",
    ).reads().stream_only(
        "计量表住这个进程的内存里，从进程起来算：一次性进程那张表恒空，答了是假话。",
    ),
    ],
};

#[cfg(test)]
#[path = "../../../../../tests/backend/control/machines/machines_replay_tests.rs"]
mod machines_replay_tests;

/// 本功能那几份 agent skill 各归哪几条帧命令（别的功能登的命令归进本功能的 skill 也写在这里），接着本功能登的不进任何 skill 的那几条。
/// 登记处的去处表 `AUDIENCE` 照 `FEATURES` 的先后把各功能这一份拼平；一条命令在全表里恰好一行（`skill_map_tests` 钉）。
const AUDIENCE: &[crate::wire::spec::AudienceRow] = &[
    (
        super::Audience::Skill(crate::faces::machines::skill::MACHINES.name),
        &[
            "deploy-install",
            "deploy-uninstall",
            "machine-read",
            "machine-find",
            "machine-wake",
            "machine-stop",
            "pubkey-push",
            "prefs-read",
            "prefs-set",
            "machines-read",
            "machines-try",
            "machines-set",
            "host-keys-forget",
            "drift-report",
            "diagnostics-report",
            "forward-start",
            "forward-stop",
            "forward-list",
            "remote-probe",
            "backend-log",
            "machine-interrupts",
        ],
    ),
    (
        super::Audience::NoSkill,
        &[
            "ccm-probe",
            "ccm-user-path",
            "machine-menu",
            "place-verdict",
            "authorized-keys-add",
            "exit-policy-read",
            "exit-policy-set",
            "features-set",
            "features-matrix",
            "plugins-add",
            "plugins-remove",
            "status-line-preview",
            "ssh-config-import",
            "data-report",
            "first-run",
            "last-seen-read",
            "last-seen-write",
            "chores-mark",
            "chores-merge",
            "agent-home-check",
            "own-io",
        ],
    ),
];
