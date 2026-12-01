//! 命令表 · 会话：连接本身（`cancel` · `stream-watch` · `ping` · 两台之间复制一组 · 桌面附件草稿 `attach-draft-*`）·
//! 历史会话与它的读面（`history-*` · `groups-*` · `session-self` · `session-fork` · `needs-*` · `tasks-list` · `resync`）·
//! 终端与起会话（`terminal-*` · `terminals-*` · `session-window` · `session-terminals` · `session-open*` · `sessions-*` · 监控板）·
//! 会话输入队（`session-queue-*`）· 起法别名与配置文件（`aliases-*` · `profiles-*` · `powershell-policy-set`）· 存好的几组（`set-*`）。

use crate::control::sessions::terminals::{TERMINALS_LIST_CAP, TERMINAL_PREVIEW_CAP};
use crate::faces::sessions::specimens;
use crate::wire::spec::{Feature, HostedForm, Product};
use crate::wire::Topic;

/// `history-read` · `history-tail` 的应答里成品住的那两处（每行一件 `read_row`，行里的记录是 `record`）。
const READ_ROWS: &[(&str, &str)] = &[("rows[]", "read_row"), ("rows[].record", "record")];

pub(super) const FEATURE: Feature = Feature {
    name: "sessions",
    tier: crate::wire::spec::Tier::Core,
    needs: &["accounts", "machines"],
    // 会话输入队的投递线程：只在占着常驻的这一个进程里起（一台只有一个投递的，同一条不会被两个进程各送一次）；
    //   终端没了恢复那一支预标信任经 `inbound::LocalFiles`。
    start: &[
        // 会话血缘的底本是读得懂的旧版（第 1 版）⇒ 写回成这一版一次（原文留 `.v1`）：不认日志的旧后端读到新版不整份重写。
        crate::wire::spec::StartSpec {
            name: "lineage-upgrade",
            run: |own| {
                if let Err(e) = crate::history::lineage::upgrade_on_start(own) {
                    tracing::warn!("[lineage] 起来时写回血缘底本没成：{}", e.logged());
                }
            },
        },
        // 组的待补（`groups-owed.json`）是读得懂的旧版 ⇒ 写回成这一版一次（原文留 `.v<N>`；升级只此一处，读不变成写）。
        crate::wire::spec::StartSpec {
            name: "groups-owed-upgrade",
            run: |own| {
                if let Err(e) = crate::history::groups_owed::upgrade_on_start(own) {
                    tracing::warn!("[groups] 起来时写回组的待补没成：{}", e.logged());
                }
            },
        },
        crate::wire::spec::StartSpec {
            name: "queue-deliver",
            run: |own| {
                crate::faces::sessions::record::session_queue_deliver::start(
                    own.clone(),
                    &super::super::LocalFiles,
                )
            },
        },
    ],
    touches: &[],
    record_cells: None,
    need_items: None,
    relay_tap: None,
    title: Some(|| copy_core::copy_text("mobDrawer.item.sessions", &[])),
    summary: "看会话、起 · 恢复 · 分叉会话、读记录、答批准与需手动、往会话里说一句、终端与历史搜索、起法别名与配置文件",
    skills: &[crate::faces::sessions::skill::QUERY, crate::faces::sessions::skill::DRIVE],
    audience: AUDIENCE,
    cardless: &[],
    // 托管终端的托管进程：`ccm -- --host-run <句柄> …`（起它的是 `control::sessions::launch::ccm` 的 `spawn_hosted`）。
    hosted: Some(HostedForm {
        args: crate::control::sessions::launch::ccm::host_run_args,
        run: crate::host::managed::run::process,
        // 托管终端起不起得来不在这里探（没有 tmux 照样能托管）。
        gap: None,
    }),
    flows: &[],
    topics: &[
        Topic::Tasks,
        Topic::Needs,
        Topic::SessionHidden,
        Topic::HistoryList,
        Topic::Groups,
        Topic::SessionQueue,
        Topic::Attach,
        Topic::Outbox,
        Topic::Profiles,
    ],
    products: &[
        Product {
            name: "record",
            tags: &[
                ("", "t"),
                ("blocks[]", "type"),
                ("content[]", "type"),
                ("speaker", "kind"),
                ("answer", "kind"),
            ],
            specimens: specimens::record,
        },
        Product {
            name: "facts",
            tags: &[],
            specimens: specimens::facts,
        },
        Product {
            name: "needs_row",
            tags: &[],
            specimens: specimens::needs_row,
        },
        Product {
            name: "index_row",
            tags: &[],
            specimens: specimens::index_row,
        },
        Product {
            name: "read_row",
            tags: &[],
            specimens: specimens::read_row,
        },
        // 会话三帧：第二个前端（手机）照格目录冻结的格逐格读，缺一格整帧当坏帧丢（会话列表有、点进去空白）。`container` · `pid` 不在内。
        Product {
            name: "session_added",
            tags: &[],
            specimens: specimens::session_added,
        },
        Product {
            name: "session_status",
            tags: &[],
            specimens: specimens::session_status,
        },
        Product {
            name: "session_left",
            tags: &[],
            specimens: specimens::session_left,
        },
        // 历史清单（`history-list`）：手机照每行写好的标题 · 时刻 · 段头与注解三格读。
        Product {
            name: "history_list",
            tags: &[],
            specimens: specimens::history_list,
        },
        // 组（`groups-read`）：手机会话列表按组分段照段头的组名 · 计数那几句与组员读。
        Product {
            name: "groups_read",
            tags: &[],
            specimens: specimens::groups_read,
        },
        // 终端名单（`terminals-list`）：样本照线上形写（`cells_catalog::from_wire`）。
        Product {
            name: "terminals_list",
            tags: &[],
            specimens: specimens::terminals_list,
        },
    ],
    oneshots: &[
        // 判「终端那边答了」读活会话表（hook 在 control 层够不着 history，由这里交进去）。
        (
            "--answer-hook",
            "<agent>",
            "会话级 hook 的客户端（待处理请求（批准 · 提问 · 计划审批）与轮次相关的事件都经由它；agent 的 hook 设置中直接调用它，不经 shell）：读取 hook 的 stdin，经本机后台服务的 `needs-ask` 提交；需要人工回答的挂起等待，拿到答案后向 stdout 输出该 agent 要求的完整响应；轮次事件（提交消息 · 轮次结束 · 空闲通知）交给后台服务记录，不输出任何内容；后台服务不在 · 连接断开 · 终端侧已先回答时，不输出任何内容。退出码恒为 0",
            |c| {
                Box::pin(crate::control::sessions::asks::hook::run(
                    c.args,
                    crate::history::live_table::states_in,
                ))
            },
        ),
        (
            "--place-self",
            "",
            "部署：暂存区中新上传的二进制读取自身字节，确认自报版本是当前版本后才用 `rename(2)` 覆盖目标位置 `~/.cc-monitor/bin/ccm`，然后把自带的整套 ccm skill 安装到默认 agent 的用户级目录（安装失败不阻断）；返回 `{placed: true, build_id, skills}`；不在暂存区时返回 `outside_staging`；自报版本不是当前版本时返回 `not_self`，并立即删除暂存文件",
            |c| Box::pin(async move { crate::control::sessions::launch::place_self::run(c.own, c.files) }),
        ),
        (
            "--unplace-self",
            "",
            "卸载：暂存区中上传的二进制删除目标位置 `~/.cc-monitor/bin/ccm`（不校验身份），再删除自身；返回 `{removed: true|false}`；不在暂存区时返回 `outside_staging`",
            |c| {
                Box::pin(async move {
                    crate::control::sessions::launch::place_self::run_unplace(c.own)
                })
            },
        ),
        (
            "--tmux-notify",
            "<backend_pid> <backend_starttime>",
            "供 tmux 钩子调用：核对身份后通知正在运行的后端立即重新扫描 tmux；身份不符时静默退出，退出码 0；不访问文件系统",
            |c| {
                Box::pin(async move {
                    crate::control::sessions::terminals::tmux_hook::notify(c.args)
                })
            },
        ),
    ],
    commands: &[
    // ── 连接本身（帧面硬臂那几条的本体是 `dispatch` 的硬臂；附件草稿那一圈本机后端替这条连接的界面编排，本体住 `control/sessions/record/attach_upload.rs`）──
    super::typed::frame::<crate::wire::conn::Cancel>(
        "取消一条运行中的命令（`target` 为该命令的 `id`）；取消不存在的 id 也返回 `ok`",
    ).target(),
    // 流只发要看的会话：本连接那份 watcher 的名单 ⇒ **只在帧面**。
    super::typed::frame::<crate::wire::conn::StreamWatch>(
        "设置本条流关注的会话（全量替换；从未设置表示关注全部）：不在列表中的会话，其记录行 · 运行表 · 主线外清单 · 实时卡片不推送到本条流（新加入列表的会话为当前每张实时卡片补发一张完整卡片，移出列表的会话移除卡片），会话出现通知 · 状态 · 轮次边界照常推送；主线外清单只推送 `branch` 中请求的会话，并基于客户端已有部分只补缺失内容；返回新加入列表的会话各自从第几行开始推送",
    ).target(),
    super::typed::asynchronous::<crate::wire::conn::Ping>("存活检测：无载荷，返回 `ok`").reads(),
    // 结局不明时按编号问主人：问的是收到它的这一台自家那份结局簿；读盘 · 试攥一下锁 ⇒ 阻塞档。
    super::typed::blocking::<crate::faces::sessions::outcome_face::OutcomeCmd>(
        "按（命令名，编号）查询本机结果记录中的对应条目：已完成（原响应 ＋ 记录时刻）· 未见过 · 执行中 · 中途中断",
    ).reads(),
    // 桌面附件草稿那一排：本机后端问会话那台（问收不收 · 送块 · 提交 · 删）、推 `changed/attach`，界面只交名单。
    super::typed::asynchronous::<crate::control::sessions::record::attach_upload::AttachDraftPut>(
        "向一条草稿的附件列表添加若干文件（桌面端放进本机暂存区的文件 ＋ 名称 · 字节）：列表不存在时按会话所在机器新建；返回当前附件列表",
    ).action(),
    super::typed::asynchronous::<crate::control::sessions::record::attach_upload::AttachDraftDrop>(
        "✕ 移除草稿附件列表中的一个文件（正在传输时取消传输；已上传完成时在目标机器上删除该编号）；返回当前附件列表",
    ).target(),
    super::typed::asynchronous::<crate::control::sessions::record::attach_upload::AttachDraftRetry>(
        "［重试］草稿附件列表：失败的 · 本机副本无法打开的重新排队，已断开的再试一次；返回当前附件列表",
    ).action(),
    super::typed::asynchronous::<crate::control::sessions::record::attach_upload::AttachDraftTake>(
        "发送：全部上传完成时返回编号（按顺序）并清空附件列表；仍有未上传完成的返回 `null`",
    ).action(),
    super::typed::asynchronous::<crate::control::sessions::record::attach_upload::AttachDraftView>(
        "草稿附件列表的当前状态（推送帧丢失 · 未带消息体时重新请求）",
    ).reads(),
    // 桌面那一端的待发：本机后端替界面交 · 撤 · 落盘 · 那台接上照原编号重交（`control/sessions/record/outbox_desk.rs`，照 `face_core::outbox` 判），
    //   推 `changed/outbox`；界面只交这几条、不交 `session-queue-put`。
    super::typed::asynchronous::<crate::control::sessions::record::outbox_desk::OutboxSay>(
        "向一条会话发送一条消息：同一条消息沿用原编号，否则生成新编号放入待发送队列（落盘），并向会话所在机器提交一次；返回本次的结果（请求进行中该消息已有结果时立即返回）",
    ).action(),
    super::typed::asynchronous::<crate::control::sessions::record::outbox_desk::OutboxWithdraw>(
        "撤回待发送队列中的一条消息：已被拒绝的 · 从未提交出去的在本地移除，状态不明的在本地移除并如实报告，其余的标记为撤回中，并按编号向会话所在机器查询",
    ).target(),
    super::typed::asynchronous::<crate::control::sessions::record::outbox_desk::OutboxListed>(
        "提交会话所在机器上该会话列表中的编号（已送达的 · 排队中的）：已送达的移出待发送队列，回执先到的消息出现在列表中即移除",
    ).target(),
    super::typed::asynchronous::<crate::control::sessions::record::outbox_desk::OutboxAck>(
        "确认该会话尚未确认的结果，直到指定编号（含）：已确认的不再随视图数据携带",
    ).target(),
    super::typed::asynchronous::<crate::control::sessions::record::outbox_desk::OutboxView>(
        "一条会话当前的待发送视图数据（推送帧丢失 · 未带消息体时重新请求）",
    ).reads(),
    super::typed::asynchronous::<crate::control::sessions::record::outbox_desk::OutboxAdopt>(
        "导入旧版界面本地存储中的待发送消息（原样字段，逐条校验结构，编号已存在的不改动；5.2.0 起提供，5.4.0 删除）",
    ).target(),
    // ── 历史会话与它的读面 ──
    // **历史注解**（星标 / 改名 / 隐藏）的读写者换成本机常驻后端 ——
    //   「文件留在原处、同一路径，不迁移、一条不丢」：文件住家里（`<家>/history-metadata.json`，后端按家推），
    //   写是自家状态，经 `Own`（`history_annotations.rs`，读不懂就拒写、只改那一条、认不出的键原样留着）。阻塞档（读写一份小文件）。删会话连带删注解在 `files-delete-session` 里一并做完，不单出一条。
    //   「上次用哪个号起的」不单出一条：一条会话的号那一份成品（`session-account`）里带着。
    super::typed::blocking::<crate::history::history_annotations::HistoryAnnotateCmd>(
        "改一条历史注解",
    ).target(),
    // **组与会话栏**（`history/groups.rs`）：组跟着组员走，每台注解文件的 `groups` 那一节只记这台有组员的那一片（名字 · 父组各带时刻与计数）；
    //   固定 · 栏上的先后（rank）· 关掉那一刻是会话注解的格。
    //   这台那一半读一份小文件 ＋ 活会话表 ⇒ 阻塞档；几台并成一份（连会话栏）由这台自己扇出（本机同进程、别的台经 `--resident-call` 问它的常驻）⇒ 异步档；
    //   写：建组只起一个 id；改名 · 解散 · 嵌套 · 栏上拖动 · 关掉由这台扇出给各片 ⇒ 异步档（扇出要 tokio 的反应堆）。进出组（连隐藏组）也经 `sessions-batch move`。
    super::typed::blocking::<crate::history::groups::GroupsHereCmd>(
        "本机的分组与侧栏部分：本机有成员的各分片 ＋ 带分组 · 固定 · 在侧栏上的会话",
    ).reads(),
    //   读 · 写都碰这一端欠别台的话（`groups-owed.json`，这一端独有的 ④）⇒ 只收本端：别台经小中继转来的不收。
    super::typed::asynchronous::<crate::history::groups::GroupsReadCmd>(
        "向各机器查询分组部分并合并（含会话侧栏）",
    ).reads()
    .local_only(),
    super::typed::asynchronous::<crate::history::groups::GroupsWriteCmd>(
        "新建分组 · 重命名 · 解散 · 嵌套 · 侧栏拖动与关闭，分发到各分片",
    ).action()
    .local_only(),
    //   扇出给各片的那一问（本机后端经 `--resident-call` 问各台 · 补发欠那台的）：只写这台那一片、不记欠 ⇒ 不只收本端；读写一份小文件 ⇒ 阻塞档。
    super::typed::blocking::<crate::history::groups::GroupsHereWriteCmd>(
        "重命名 · 解散 · 嵌套 · 摆放 · 关闭，只写本机的分片（由本机后端分发）",
    ).target(),
    // agent 自问（本体 `history/session_self.rs`，标记类型住 `faces/sessions/session_self_face.rs`）：调用进程往上找这台的哪一条会话，组转给常驻问到各台 ⇒ 异步档；一次性 CLI 面 `--session-self`。
    super::typed::asynchronous::<crate::faces::sessions::session_self_face::SessionSelfCmd>(
        "我是哪条会话 · 在哪几组 · 组员有谁",
    ).reads(),
    // 一段 Markdown 原文解析成块树（纯函数、不碰盘；长正文解析几毫秒 ⇒ 阻塞档，不占反应堆）。
    super::typed::blocking::<crate::faces::sessions::record::md_doc_face::MdDocCmd>(
        "把一段 Markdown 原文解析为块树，两端按树排版（`as`：`prose` 按原文、`refs` 把相应段落解析为计划节点引用 · `tool_result` 先去掉 Read / Grep 的行号前缀）",
    ).reads(),
    // ── 只读查询面上线 —— 层 1 ＋ ──────────
    //
    // 🔴 **这八条此前全是一次性子命令**：monitor 每问一次就新拨一条 SSH（握手 ＋ 鉴权 ＋ exec），
    //   而这条长连接明明已经在那儿。账号那两条还被一个 10 秒的轮询按台数翻倍。
    //   ⇒ 登记上来，monitor 改走已有的 `inbound_client`，那些逐次拨号与轮询一起删。
    //
    // 🔴 **处理器住顶层 `read_face`，与 `files/` 同一个理由**：入方向不许出现 `observe::`
    //   （`inbound_never_reaches_into_the_observe_layer`），而查询本体住 `observe/`。
    //   `read_face` 只做换壳 —— 查询本体住 `observe/`，`out` 是内存。
    //   每条有一个派生的 CLI 面（`--history-read` …），子命令闸门（`stream::cli::is_subcommand`）从本表派生认它。
    //
    // ⚠ 全在 `Run::Blocking`：它们都做文件 I/O（`history-search` 扫全库）。代价同 `files-*`：
    //   `cancel` 命中时回 `not_cancellable`（不撒谎）。
    // **历史页的平铺清单**（`history_list.rs`）：跨项目一次出成品 —— 每行的状态与「能做什么」· 按项目的分组 · 搜标题 / 第一句 / 项目名。
    //   远端那一份由本进程问那台的常驻（`--resident-call` ⇒ `history-listing`，带记号只拿变了的）、记着副本（`history/remote_listing.rs`）；
    //   并注解、筛、排都在这台。
    super::typed::asynchronous::<crate::history::history_list::HistoryListCmd>(
        "历史页的平铺会话清单",
    ).reads()
    .places(&[("", "history_list")]),
    // 历史页那一列（`history_browse.rs`）：几台的清单在这里并成一列（行按 `at`、组按 `order`、分叉挂父会话、按项目开合），界面只问看得见的那一窗。
    //   远端那几台读本进程记着的副本，`fresh` 里的那几台先同步一次（并着等）。扫这台在阻塞池里 ⇒ 异步档。
    super::typed::asynchronous::<crate::history::history_browse::HistoryBrowseCmd>(
        "历史页的一列（多台机器合并为一列）",
    ).reads(),
    // 这台自己的清单按带键集合答（备忘住本进程、只在被问时比）：别的后端经 `--resident-call` 问它，记着副本。扫记录树在阻塞池里 ⇒ 异步档。
    super::typed::asynchronous::<crate::history::remote_listing::HistoryListingCmd>(
        "本机的清单（按标记只返回有变化的部分）",
    ).reads(),
    // 全文搜索那两条：入参 · 回包 · 错误码都是类型（`faces/sessions/history/search_face.rs`）。搜索扫全库 ⇒ 阻塞档；
    //   几台合一份由这台自己扇出（本机同进程、别的台经 `--resident-call` 问它的常驻，扫盘在阻塞池里）⇒ 异步档。
    super::typed::blocking::<crate::faces::sessions::history::search_face::HistorySearch>("全文搜索").reads(),
    super::typed::asynchronous::<crate::faces::sessions::history::search_face::HistorySearchMerge>(
        "在各机器上搜索并合并结果",
    ).reads(),
    super::typed::blocking::<crate::faces::sessions::history::history_face::HistoryRunCmd>("一个子运行的记录").reads()
        .places(&[("rows[].record", "record")]),
    // resume 之前问「这条会话的记录还在不在」。同族同档（一次目录枚举 ⇒ 阻塞档）、
    // 同一个只读宿主。**只收 sid**（找文件那一步与分叉 / 删会话同一份 `agents::find_session`）。
    super::typed::blocking::<crate::faces::sessions::history::history_face::HistoryRecordCmd>(
        "这条会话的记录还在不在",
    ).reads(),
    // 按**行号**取回（没接骨架的会话丢掉的正文从这里要回来）。同族同档、同一个只读宿主。
    super::typed::blocking::<crate::faces::sessions::history::history_face::HistoryLinesCmd>("按行号取回一段").reads()
        .places(&[("lines[].record", "record")]),
    // 按引用取回一张图（记录行上线只带引用，画到那一格才问）。同族同档、同一个只读宿主。
    super::typed::blocking::<crate::faces::sessions::history::history_face::HistoryImageCmd>("按引用取回一张图").reads(),
    // 拉一段正文的代码高亮（树里的代码块不带高亮，两端建一段时交那一段的代码块来问）。算高亮吃 CPU ⇒ 阻塞档。
    super::typed::blocking::<crate::faces::sessions::record::prose_hl_face::ProseHlCmd>("拉一段正文的代码高亮").reads(),
    super::typed::blocking::<crate::faces::sessions::history::history_face::HistoryReadCmd>(
        "按字节分页读一份会话",
    ).reads()
    .places(READ_ROWS),
    // 按字节分页读、出记录行（`read_face.rs` 那一臂 ＋ `observe/query/body.rs`）。同族同档、同一个只读宿主。
    super::typed::blocking::<crate::faces::sessions::history::history_face::HistoryPageCmd>(
        "按字节分页读，出记录行",
    ).reads()
    .places(&[("lines[].record", "record")]),
    // 骨架索引与大纲清单上帧面（此前它们在远端走逐次拨号 —— `STILL_DIALED` 那两行）。
    // 同族同档（同步文件 I/O ⇒ 阻塞档）、同一个只读宿主（`read_face::answer`）。
    // 会话内查找上帧面（此前走逐次拨号 —— `STILL_DIALED` 那一行）。同族同档。
    // 一轮的摘要（`read_face.rs` 那一臂 ＋ `observe/recognize/turns.rs`）。同族同档、同一个只读宿主；`from` 是某一轮的 `at`。
    super::typed::blocking::<crate::faces::sessions::history::history_face::HistoryTurnsCmd>("一轮的摘要").reads(),
    super::typed::blocking::<crate::faces::sessions::history::history_face::SessionsNeedsCmd>(
        "本机上需手动处理的会话清单",
    ).reads(),
    // 各台需手动的清单合成一个先后：这台自己问到各台的 `sessions-needs`（别的台经 `--resident-call`），排好再答 ⇒ 异步档（同 `history-search-merge`）。
    super::typed::asynchronous::<crate::faces::sessions::history::history_face::NeedsMergeCmd>(
        "向各机器查询需手动处理的会话，合并为一个排序",
    ).reads(),
    // 答批准 / 提问 / 批计划（`control/sessions/asks/`）：会话级答题 hook 经 `needs-ask` 挂一条、阻塞等；任一出口经 `needs-answer` 答，第一个答案落下。
    //   挂着的请求住常驻进程里 ⇒ 两条都只在帧面（`needs-ask` 要本连接的号 ⇒ 硬臂；`needs-answer` 登记行上写 `.stream_only`）。
    super::typed::frame::<crate::control::sessions::asks::NeedsAsk>(
        "待处理请求的 hook 挂起一条请求并等待回答（供 hook 客户端 `--answer-hook` 使用；本连接断开时移除）",
    ).action(),
    // 锁一下登记表、交给 hook 那一头的通道：不碰盘、不起进程、不等 ⇒ 普通异步档（没有 await 点，也就没什么可撤的）。
    super::typed::asynchronous::<crate::control::sessions::asks::NeedsAnswerCmd>(
        "回答一条挂起的待处理请求（`needs.ask`）：第一个答案生效，其余返回「别处已答」（`gone` ＋ 说明）",
    ).cas("ask")
    .stream_only(
        "答的是**常驻进程里挂着的那一条**（`control::sessions::asks` 的登记表：答题 hook 经常驻那条连接挂进来、在那儿阻塞等）——\
         一次性进程里那张表永远是空的，答哪一条都只能回 `not_found`，是假话 ⇒ 真依赖流语义。",
    ),
    // 会话事实（`observe/recognize/facts.rs`）。只收路径：接着上一次算由后端按路径留着（`observe::record_scan`）。
    super::typed::blocking::<crate::faces::sessions::history::history_face::HistoryFactsCmd>("会话事实").reads()
        .places(&[("", "facts")]),
    super::typed::blocking::<crate::faces::sessions::history::history_face::HistoryBranchCmd>("主线外清单").reads(),
    super::typed::blocking::<crate::faces::sessions::history::history_face::HistoryFindCmd>("会话内查找").reads(),
    super::typed::blocking::<crate::faces::sessions::history::history_face::HistoryIndexCmd>("会话骨架索引").reads(),
    super::typed::blocking::<crate::faces::sessions::history::history_face::UserInputsCmd>("「人说过的话」清单").reads(),
    // 尾段那张图 ＋ 手上那一份（`held`）续不续得上 ＋ 第一页正文，一问交回（续传的判定只在这里）。
    super::typed::blocking::<crate::faces::sessions::history::history_face::HistoryTailCmd>(
        "一份会话的末尾部分：客户端已有部分如何衔接，并附第一页正文",
    ).reads()
    .places(READ_ROWS),
    // 分叉：本体 `control/sessions/launch/fork_write.rs::run_inner`（
    //   读 → 适配层的分叉变换（`agents::build_branch_records`）→ `O_EXCL` 新建）。本机远端同一条长连接；读整份 jsonl ⇒ 阻塞档。
    //   回复多一格 `launch`：分叉之后起要的三格事实（`control/sessions/launch/fork_launch.rs`，宿主 `faces/sessions/launch/fork_face.rs` 收齐）。
    super::typed::blocking::<crate::faces::sessions::launch::fork_face::SessionFork>(
        "从某条消息处分叉出一个新会话",
    ).action(),
    // 手动对齐：整机（或 `sid` 只对一个会话）重跑起步那套对齐，回差异。阻塞档：等每份 watcher 做完。
    super::typed::blocking::<crate::stream::resync_face::ResyncCmd>(
        "手动对齐：重发这条流上的会话状态",
    ).reads()
    .stream_only(
        "它对齐的是本进程里在跑的 watcher；一次性进程里一份都没有，只能答 `watchers: 0` —— 那是假话。",
    ),
    // ── 功能侧只读查询 —— 远端会话的任务列表（`parity_ledger` `session.tasks`）──
    //
    // 🔴 此前只有 monitor 直读**本机** `tasks/<sid>/` 那一条路，远端 tab 永远拿不到任务。
    //   本机后端与远端后端是同一个二进制 ⇒ 读法搬到这里，monitor 按 origin 问（本机也走这里）。
    // ⚠ 宿主是 `feature_face`，**不是** `read_face`：monitor 侧有一条两向判据数的正是
    //   「交给 `read_face::answer` 的 == `C1` 那八条」，本族不在其中（理由全文在 `feature_face` 头注）。
    // ⚠ 阻塞档：读一个目录 ＋ 每个任务文件各一次。`cancel` 命中回 `not_cancellable`（不撒谎）。
    super::typed::blocking::<crate::faces::feature_face::TasksListCmd>("一个会话的任务列表").reads(),
    // ── 终端与起会话 ──
    // 〔「待迁」最后一行〕**开终端那一串**：`{machine, saved?, jump?, prefer?, command}` ⇒ `{command}`（按本机终端方言的一行：
    //   远端 Windows `& '<ssh 全路径>' -t[ -J …] -p … [-i …] user@host -- '<bash -lic …>'`、别处同一组参数的 POSIX shell 一行；本机就是那一串本身）。
    //   只收那台的名字，组请求照本机后端的机器表（`dial/mod.rs::dial_named`），本体 `dial/terminal.rs`。
    //   查几个文件找 ssh 客户端（`platform/ssh_client.rs`）⇒ 阻塞档；不拨号、不起进程。
    super::typed::blocking::<crate::dial::terminal::TerminalSsh>(
        "为一台机器打开终端时要运行的命令行",
    ).reads(),
    // ↗ 那一问：这条会话在这台电脑上的哪儿：`{machine, sid}` ⇒ `{labels, chain:[{pid, name, start}…], why?, addr?}`
    //   （`faces/sessions/session_window_face.rs`）。异步档：远端会话经 `--resident-call` 问那台的 `session-terminals`；
    //   读 `/proc` · 起一次 `tmux list-clients` · 读连接表 ＋ 进程表四格放阻塞线程。只在被问时答。
    super::typed::asynchronous::<crate::faces::sessions::session_window_face::SessionWindowCmd>(
        "该会话在本机的位置（窗口标签 · 进程链，或原因）",
    ).reads()
    .ui_only(
        "它答「这条会话在这台电脑上的哪儿」（窗口标签 · 进程链），只给界面接着找窗口、拉前用；\
         同 `session-terminals`，只有能拉前桌面窗口的那一方用得着。",
    ),
    // 此刻是哪个终端在显示这个会话：`{sid}` ⇒ `{terminals:[{ssh, activity}…], why?}`（`observe/session_terminals.rs`）。
    //   问它的是别台的本机后端（`session-window` 的远端一半）。阻塞档：读 `/proc` ＋ 在 tmux 里时起一次 `tmux list-clients`。零定时器，只在被问时答。
    super::typed::blocking::<crate::faces::feature_face::SessionTerminals>(
        "此刻是哪个终端在显示这个会话",
    ).reads()
    .ui_only(
        "它答「此刻哪个终端在显示这个会话」，唯一的用处是界面点 ↗ 那一刻、本机后端经 `--resident-call` 问它（`session-window` 的远端一半），\
         再把那个窗口拉到前面；只有能拉前桌面窗口的那一方用得着，第二个前端也不用。",
    ),
    // 终端管理 L1 三条（`control/sessions/terminals/mod.rs`）：只认名单里的终端（句柄 / sid），不收 tmux 目标串；送字送键过身份门。
    //   阻塞档（起 tmux）；只抓一次、只送一次，轮询归调用方。
    super::typed::blocking::<crate::control::sessions::terminals::terminals_wire::TerminalsListCmd>(
        "本机的终端列表（两种宿主结构相同，每行带宿主）",
    ).reads()
    .capped(TERMINALS_LIST_CAP)
    .places(&[("", "terminals_list")]),
    // 「终端」视图那张名单（`faces/sessions/terminals/terminals_board_face.rs`）：这台那几行写成成品（阻塞档：起 tmux · 读活会话表）；
    //   本机后端问到各台合成一份（异步档：别的台经常驻问 `terminals-board-here`，没答的进那一组的 `down`）。
    super::typed::blocking::<crate::faces::sessions::terminals::terminals_board_face::TerminalsBoardHereCmd>(
        "本机「终端」视图的各行（只列 cc-monitor 启动的，已排序、文字已生成）",
    ).reads(),
    super::typed::asynchronous::<crate::faces::sessions::terminals::terminals_board_face::TerminalsBoardCmd>(
        "「终端」视图的列表（向各机器查询并合并：每台机器一组 · 四个筛选项的计数）",
    ).reads(),
    // 终端名单「结束所选」· 起会话占位［结束］那一批（`faces/sessions/terminals/terminals_end_face.rs`）：按台分组，本机那一组同进程逐项走 `terminal-end` 的本体，
    //   别的台经常驻问它自己那一组；逐条照原序、合好那一句（同结束一批会话那一句）。异步档。
    super::typed::asynchronous::<crate::faces::sessions::terminals::terminals_end_face::TerminalsEndCmd>(
        "跨多台机器结束一批终端（按机器分组执行，按原顺序合并结果说明）",
    ).target(),
    // 监控板（`faces/sessions/monitor_board_face.rs`）：这台那几条会话的序 · 活不活 · 在跑几个（只读进程里那两本）；
    //   本机后端问到各台合成一份（别的台经常驻问 `monitor-board-here`，没答的那一组带那台离线那一句）。
    super::typed::asynchronous::<crate::faces::sessions::monitor_board_face::MonitorBoardHereCmd>(
        "监控板中本机的各项（序号 · 是否存活 · 运行中的 agent 数；不识别的不返回）",
    ).reads(),
    super::typed::asynchronous::<crate::faces::sessions::monitor_board_face::MonitorBoardCmd>(
        "监控板（向各机器查询并合并：分组 · 组内顺序 · 组头 · 汇总说明）",
    ).reads(),
    super::typed::blocking::<crate::control::sessions::terminals::terminals_wire::TerminalPreviewCmd>(
        "抓一个终端的一屏（只抓一次，轮询归调用方）",
    ).reads()
    .capped(TERMINAL_PREVIEW_CAP),
    super::typed::blocking::<crate::control::sessions::terminals::terminals_wire::TerminalInputCmd>(
        "往一个终端送字或送键（过身份门）",
    ).action()
    .capped(TERMINAL_PREVIEW_CAP),
    // 托管终端只有一个写者：接管 · 交还（`control/sessions/terminals/mod.rs::hold_on`；tmux 那一形回 `not_managed`）。
    super::typed::blocking::<crate::control::sessions::terminals::terminals_wire::TerminalTakeInputCmd>(
        "替自报的前端接管托管终端的输入",
    ).target()
    .capped(TERMINAL_PREVIEW_CAP),
    super::typed::blocking::<crate::control::sessions::terminals::terminals_wire::TerminalReleaseInputCmd>(
        "交还托管终端的输入",
    ).target()
    .capped(TERMINAL_PREVIEW_CAP),
    // 会话 ■：中断这一轮，不进输入队、不靠持有输入（`control/sessions/terminals/mod.rs::interrupt_on`；托管那一形经托管口 `interrupt`）。
    super::typed::blocking::<crate::control::sessions::terminals::terminals_wire::SessionInterruptCmd>(
        "中断一条会话的当前轮次（不进入输入队列、不更换持有者）",
    ).action()
    .capped(TERMINAL_PREVIEW_CAP),
    // 按名单里的句柄结束一个终端，两种宿主同一条（`control/sessions/terminals/kill.rs::end_terminal`）。
    //   期限：名单一趟 ＋ 结束 / 接管那一下（托管口每读一下 5 s 期限），同送字那一档。
    super::typed::blocking::<crate::control::sessions::terminals::kill::TerminalEnd>("结束名单里的一个终端").target()
        .capped(TERMINAL_PREVIEW_CAP),
    super::typed::blocking::<crate::faces::sessions::session_commands_face::SessionCommandsCmd>(
        "一条会话可用的斜杠命令与 Skill（内置 ＋ 本项目 ＋ 它所用账号的配置目录）",
    ).reads(),
    super::typed::asynchronous::<crate::faces::sessions::compose_hint_face::ComposeHintCmd>(
        "输入框打 `/` 那张补全列表（命令表按台 · 会话缓存，列表刚打开才重拉）",
    ).reads(),
    super::typed::asynchronous::<crate::faces::sessions::session_model_face::SessionModel>(
        "切换模型（终端打开时向该 agent 发送对应的命令行，并从记录中读回切换结果；等待用户输入时不发送；终端已关闭时记录下来，下次恢复时按它启动）",
    ).target(),
    super::typed::blocking::<crate::faces::sessions::session_mode_face::SessionPermission>(
        "切换权限模式（终端打开时按该 agent 的循环键，等待重绘并读回，直到切换到目标为止，最多循环一圈；等待用户输入时不按键；终端已关闭时记录下来，下次恢复时按它启动）",
    ).target(),
    // 终端实时预览三条（`control/sessions/terminals/terminal_follow.rs`）：订阅名单里一个终端的画面，有变化就推一整屏（`terminal_screen` 帧），
    //   一帧在途、客户端回执之后才推下一帧；停了推 `terminal_follow_end`。都是帧面硬臂（`How::Frame`，同 `cancel` · `stream-watch`）：要碰本连接的票表与应答通道 ⇒ **只在帧面**。
    super::typed::frame::<crate::control::sessions::terminals::terminal_follow::TerminalFollow>(
        "订阅一个终端的画面（有变化时推送整屏，同一时刻只有一帧在途、等待回执；订阅 tmux 终端时目标机器上多一个只读客户端，用户自己配置的 client-attached / client-detached 钩子会被它触发）",
    ).target(),
    super::typed::frame::<crate::control::sessions::terminals::terminal_follow::TerminalFollowAck>(
        "订阅的第 `seq` 帧画完了（画面有变化就推下一帧）",
    ).target(),
    super::typed::frame::<crate::control::sessions::terminals::terminal_follow::TerminalUnfollow>(
        "退订一个终端的画面（幂等，不发收尾帧）",
    ).target(),
    // 一批会话的停：每一个同单个那一条（`terminal-end`，按名单句柄），逐个答结局。
    //   阻塞档（逐个起 tmux）；要动 tmux / 读记录的几样由帧面那层壳交进去（`faces/sessions/launch/session_batch_face.rs`）。
    super::typed::blocking::<crate::faces::sessions::launch::session_batch_face::SessionsStop>(
        "停一批会话（逐个答，一个不成不挡下一个）",
    ).target()
    .capped(crate::control::sessions::launch::session_batch::BATCH_CAP),
    // 一批会话跨几台（`faces/sessions/launch/sessions_batch_face.rs`）：停 · 起 · 隐藏 · 固定，本机那一组同进程做，别的台经常驻问它自己那一组；逐条照原序、合好那一句。异步档。
    super::typed::asynchronous::<crate::faces::sessions::launch::sessions_batch_face::SessionsBatchCmd>(
        "跨多台机器处理一批会话（按机器分组执行，按原顺序合并结果说明）",
    ).target(),
    super::typed::blocking::<crate::faces::sessions::launch::session_batch_face::SessionsWhere>(
        "一批会话各自位于本机的哪个终端",
    ).reads()
    .capped(crate::control::sessions::launch::session_batch::SESSIONS_WHERE_CAP),
    // **起会话 · 恢复 · 接回 —— 一个请求**（`control/sessions/launch/session_open/`，宿主 `faces/sessions/launch/session_open_face.rs`）：意图进去，这台判号 · 放在哪 ·
    //   记录在不在 · 已有进程在写 · 在跑 / 就地 / 新开，回「落在哪 ＋ 要开终端就跑这一行」；每个码的那一句后端写好。
    super::typed::blocking::<crate::faces::sessions::launch::session_open_face::SessionOpen>("启动会话 · 恢复 · 附加（一个请求：放在哪里 ＋ 需要打开终端时要运行的命令行）").action()
        .capped(crate::control::sessions::launch::session_open::OPEN_CAP),
    // 等起好的会话报到（`control/sessions/session_arrive.rs`）：`session-open` 回包的 `arrival` 原样交回，期限 ＝ 请求信封的期限；
    //   没见到 ⇒ 那一句（起在 tmux 里的带那一屏末几行）。
    super::typed::asynchronous::<crate::faces::sessions::session_arrive_face::SessionArrive>("等起好的会话报到").reads()
        .stream_only(
            "它等的是常驻进程那份 watcher 报出来的会话；一次性进程里没有 watcher，只能当场答「没见到」—— 那是假话。",
        ),
    // 起新会话框打开时问一次：这台最近用过的目录 · 能放在哪几种 · 能起哪几家 · 分叉源会话的三格（只读，不写分支记录）。
    super::typed::blocking::<crate::faces::sessions::launch::session_open_face::SessionOpenFacts>(
        "起新会话那个框要的事实：最近目录 · 能放在哪几种 · 有哪几家 agent · 分叉时原会话的起法",
    ).reads(),
    // 工作目录那一格失焦时问：在不在 · 这台此刻会给它铸的终端名（没 tmux ⇒ `null`）。
    super::typed::blocking::<crate::faces::sessions::launch::session_open_face::SessionOpenDir>(
        "起新会话前核一个目录：在不在 · 会用哪个终端名",
    ).reads(),
    // ── 会话输入队 ──
    // 队住会话所在那台（`history/session_queue.rs`，`~/.cc-monitor/session-queue/<sid>.json`），序号由那台发：
    //   入参带 `machine`，本机 ⇒ 就地读改写（阻塞线程上）；别台 ⇒ 经 `--resident-call` 交给那台的常驻（`faces/sessions/record/session_queue_hop.rs`），
    //   够不到 ⇒ `offline`、本机不写 ⇒ 异步档。
    super::typed::asynchronous::<crate::faces::sessions::record::session_queue_face::SessionQueuePutCmd>(
        "往一条会话投一句（排进那条会话的队；同 id 只入队一次，同一端按端序号保序）",
    ).keyed("id"),
    super::typed::asynchronous::<crate::faces::sessions::record::session_queue_face::SessionQueueCancelCmd>(
        "从队列中移除一条尚未发送的消息",
    ).target(),
    super::typed::asynchronous::<crate::faces::sessions::record::session_queue_face::SessionQueueReadCmd>(
        "一条会话此刻的队列名单",
    ).reads(),
    // 编辑已发的一句、发送那一下的选项：只读，问会话所在那台（同上，经输入队那一跳）⇒ 异步档。
    super::typed::asynchronous::<crate::faces::sessions::launch::session_rewind_face::SessionRewindOptionsCmd>(
        "编辑已发送的消息时，点击发送后提供哪些选项（如何回退 · 何时回退）",
    ).reads(),
    // ── 别名与配置文件 ──
    super::typed::blocking::<crate::control::sessions::launch::aliases::AliasesRead>("启动文件候选（用于接入设置）").reads()
        .capped(crate::control::sessions::launch::aliases::ALIASES_READ_CAP),
    super::typed::blocking::<crate::faces::sessions::launch::profiles_face::ProfilesRead>(
        "读回配置文件整份：每段自己写的几项 · 能不能用 · 链接还是终端函数 · 表单回填",
    ).reads(),
    super::typed::blocking::<crate::faces::sessions::launch::profiles_face::ProfilesResolve>(
        "一段合并后的合并表与「等于」行（可按未保存的表单计算）",
    ).reads(),
    super::typed::blocking::<crate::control::sessions::launch::aliases::page::ProfilesImpactCmd>(
        "这几处改动会让哪几段合下来变（改前改后）",
    ).reads(),
    super::typed::blocking::<crate::control::sessions::launch::aliases::page::ProfilesBasesCmd>(
        "「基于」下拉能选的几段（选了不成圈）",
    ).reads(),
    super::typed::blocking::<crate::control::sessions::launch::aliases::page::ProfilesWrite>(
        "按条目改配置文件（手写的注释与排版留着），照它补链接 / 终端函数",
    ).action(),
    super::typed::blocking::<crate::faces::sessions::session_set_face::SetPlanCmd>(
        "补足一组会话的预览：每行已有几个 · 再起几个 · 进哪个组 · 起不了的原因",
    ).reads(),
    super::typed::blocking::<crate::faces::sessions::session_set_face::SetLaunchCmd>(
        "照存好的一组补足、逐条起：起之前写好组注解，一条不行不挡别的",
    ).target(),
    super::typed::blocking::<crate::control::sessions::launch::aliases::AliasesBlockRender>("别名块预览").reads(),
    super::typed::blocking::<crate::control::sessions::launch::aliases::AliasesBlockInstall>(
        "别名块装进人选的那份启动文件",
    ).target(),
    super::typed::blocking::<crate::control::sessions::launch::aliases::AliasesBlockRemove>("别名块卸掉").target(),
    // 起一次那一代 PowerShell（同步子进程）⇒ 阻塞档。
    super::typed::blocking::<crate::control::sessions::launch::aliases::PowershellPolicySet>(
        "把该版本 PowerShell 的执行策略设为当前用户 `RemoteSigned`",
    ).target()
    .capped(crate::control::sessions::launch::aliases::POLICY_SET_CAP),
    ],
};

/// 本功能那几份 agent skill 各归哪几条帧命令（别的功能登的命令归进本功能的 skill 也写在这里），接着本功能登的不进任何 skill 的那几条。
/// 登记处的去处表 `AUDIENCE` 照 `FEATURES` 的先后把各功能这一份拼平；一条命令在全表里恰好一行（`skill_map_tests` 钉）。
const AUDIENCE: &[crate::wire::spec::AudienceRow] = &[
    (
        super::Audience::Skill(crate::faces::sessions::skill::QUERY.name),
        &[
            "history-annotate",
            "groups-read",
            "history-list",
            "history-search",
            "history-run",
            "history-lines",
            "history-read",
            "history-page",
            "history-turns",
            "history-facts",
            "history-branch",
            "history-find",
            "history-index",
            "history-user-inputs",
            "history-tail",
            "tasks-list",
            "terminals-list",
            "terminals-board",
            "monitor-board",
            "terminal-preview",
            "sessions-where",
            "session-account",
        ],
    ),
    (
        super::Audience::Skill(crate::faces::sessions::skill::DRIVE.name),
        &[
            "groups-write",
            "needs-answer",
            "session-fork",
            "terminal-ssh",
            "terminals-end",
            "terminal-input",
            "terminal-take-input",
            "terminal-release-input",
            "session-interrupt",
            "terminal-end",
            "session-commands",
            "session-model",
            "session-permission",
            "sessions-stop",
            "sessions-batch",
            "session-open",
            "session-arrive",
            "session-queue-put",
            "session-queue-cancel",
            "session-queue-read",
            "profiles-read",
            "profiles-write",
            "ccm-print",
        ],
    ),
    (
        super::Audience::NoSkill,
        &[
            "cancel",
            "stream-watch",
            "attach-draft-put",
            "attach-draft-drop",
            "attach-draft-retry",
            "attach-draft-take",
            "attach-draft-view",
            "outbox-say",
            "outbox-withdraw",
            "outbox-listed",
            "outbox-ack",
            "outbox-view",
            "outbox-adopt",
            "groups-here",
            "groups-here-write",
            "md-doc",
            "history-browse",
            "history-listing",
            "history-search-merge",
            "history-record",
            "history-image",
            "prose-hl",
            "sessions-needs",
            "sessions-needs-merge",
            "needs-ask",
            "resync",
            "session-window",
            "session-terminals",
            "terminals-board-here",
            "monitor-board-here",
            "compose-hint",
            "terminal-follow",
            "terminal-follow-ack",
            "terminal-unfollow",
            "session-open-facts",
            "session-open-dir",
            "session-rewind-options",
            "aliases-read",
            "profiles-resolve",
            "profiles-impact",
            "profiles-bases",
            "set-plan",
            "set-launch",
            "aliases-block-render",
            "aliases-block-install",
            "aliases-block-remove",
            "powershell-policy-set",
        ],
    ),
];
