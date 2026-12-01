//! 命令表 · 文件管理：`files-*`（读 · 写 · 上传的提交 · 解压 · 删历史会话）· 书签 `bookmarks-*`。

use crate::wire::spec::Feature;
use crate::wire::Topic;

pub(super) const FEATURE: Feature = Feature {
    name: "files",
    tier: crate::wire::spec::Tier::Core,
    needs: &["machines", super::sessions::FEATURE.name],
    start: &[],
    touches: &[],
    record_cells: None,
    need_items: None,
    relay_tap: Some(crate::control::files::batch_run::far_seen),
    title: Some(|| copy_core::copy_text("mobDrawer.item.files", &[])),
    summary: "各机器上的文件：列出 · 读取 · 写入 · 搜索 · 在两台机器之间传输",
    skills: &[crate::faces::files::skill::FILES],
    audience: AUDIENCE,
    cardless: &[],
    hosted: None,
    flows: &[],
    topics: &[Topic::FilesDir],
    // 列一个目录（`files-ls`）。
    products: &[crate::wire::spec::Product {
        name: "files_ls",
        tags: &[],
        specimens: crate::faces::files::files_face::specimens,
    }],
    oneshots: &[],
    commands: &[
        // ── `files-read` 这一族上线 ────────────────────────────
        //
        // 🔴 **处理器不住 `control/`，这是本仓第一条** —— 而且它必须不住那里：
        //   `control/` 的定义是「**会改变世界**」（`§1.1` 第二条线），而这一族整族纯读
        //   （边界①，`readonly_guard` 4259 行一行没动）；
        //   而读面 `observe/` 又被入方向头注那条硬约束挡着（`inbound` 不许出现 `observe::`，
        //   `inbound_structure_guards::inbound_never_reaches_into_the_observe_layer` 在钉）。
        //   ⇒ 它住顶层 `files/`（`lib.rs` 一条 `pub mod`）。入方向头注那句「每条命令的处理器属于 `control/`」
        //   由此收窄成「**不在入方向里实现**」——那才是它真正保的东西。
        //
        // 🔴 **四条的 `run` 长得一模一样，那是刻意的**：命令名从 `r.cmd` 来，
        //   而 `r.cmd` 正是 `lookup()` 用来选中这条 spec 的那个串
        //   （CLI 面同理，`stream::cli` 拿 `spec.name` 填它）⇒ 「登记的名字」与
        //   「真正被调的能力」**在类型上是同一个值**，抄错一条能力名这件事不可表示。
        //   翻译（`-` → `.`）只有 `files::answer_wire` 一处，理由整段在那个函数的头注。
        //
        // ⚠ 四条全在 `Run::Blocking`：`files::answer` 是**同步**函数，前两条真的做文件系统
        //   I/O，`files-find` 在 64 万条量纲上的现打外推是 20–50 ms——
        //   那是不该占住 worker 的时长；而把「哪条够快可以走 `Run::Async`」拆成两档，
        //   等于给同一个同步入口记两份账。⇒ 一族一档。
        //   代价如实写：它们因此**取消不掉**，`cancel` 命中时回 `not_cancellable`（不撒谎）。
        // ── 裁出来的第五、第六条 ──────────────
        //
        // 🔴 **它们是那两段「机制」的线上面** —— 那张三段表（建索引 / 保鲜 / 查询）里，
        //   没有这两条，`files::index::rebuild_once` 与 `files::browse_watch::set_browsing`
        //   **零生产调用方** ⇒ 真机上 `files-find` 恒回 `index_missing: true`。
        //
        // 🔴 **节拍不归后端**：这两条与抓屏那条原语**同一形** ——
        //   「**只做一次**……『隔多久再做一次』留在调用方」（后端只给机制，不给偏好），
        //   `no_timer_guard` 在后端侧零容忍地钉着。
        //   ⚠ **别把这两条读成「那个缺口填上了」**：调用方不发这条命令，
        //   索引照旧永远不会自己变新，而「调用方到底发不发」后端这棵树的判据钉不住。
        //
        // ⚠ 两条的 `run` 与同族那四条逐字同形，理由同上一段（名字从 `r.cmd` 来 ⇒
        //   「登记的名字」与「真被调的能力」在类型上是同一个值）。
        // ── 把那份零消费者的写原语接上 ──
        //
        // 🔴 **这一条是本族第一条会往盘上写的命令，而它不花用户那句「允许」**：
        //   `files/write.rs` 09-19 那时在 `readonly_guard` 的写白名单上（今天写经 `Face`），
        //   射程逐字是「`O_EXCL` 新建一份**此前不存在**的文件；不删、不改名、不覆盖、不建目录」
        //   ⇒ 接上它**没有放宽任何一层判据**（`readonly_guard` 一行没动）。
        //   它此前的形状与 `files.ls` 同一形：**能力在那儿，没人接**（那份文件头注逐字
        //   「它今天没有调用方」）。本条就是那个调用方。
        //
        // 🔴 **处理器住 `control/`，与 `files-read` 那六条刻意不同层**：`control/` 的定义是
        //   「**会改变世界**」（`§1.1` 第二条线）—— 这一条真的改变世界，所以它回到了那一层；
        //   而 `files/` 那一族整族纯读（边界①），**一个字节都不许被这一条带脏**。
        //   ⇒ 两面分家：`files-*` 这个线上前缀底下从此有两族，
        //   由 `inbound_structure_guards` 那两条**互不相交**的相等断言各钉一族。
        //
        // ⚠ **CLI 面是自动来的，不是选的**：`stream::cli::cli_exposed` = 非帧面硬臂（`!spec.run.on_frame_arm()`）
        //   ⇒ 这一条同拍进了子命令闸门（`stream::cli::is_subcommand`，从本表派生）。
        //   ⇒ 「入口窄」这件事不靠命令面，靠写句柄：本族用 typed 的 `Facing` 那一档，分派那一层才递 `Face`，
        //   别族拿不到它。理由整段在 `files/write.rs` 头注「写怎么被挡住」那一节。
        super::typed::blocking::<crate::faces::files::files_write_face::FilesCreate>(
            "在文件管理目标根底下新建一份此前不存在的文件",
        )
        .action(),
        // ── 改动既有数据的那五条 ──────────
        //
        // 🔴 **这五条才花掉用户那句话**：「现在只允许后端的文件管理部分写文件」。
        //   处理器同住 `files/write.rs`，写都经分派递进来的 `Face`（`Facing` 那一档只许本族用）。
        //   ⚠ 本段五条与上面 `files-create` 的 `run` 逐字同形（名字从 `r.cmd` 来）。
        // ⚠ 全在阻塞档：同步文件系统 I/O（外加围栏那几次 `canonicalize`），开跑之后打不断
        //   ⇒ `cancel` 命中时回 `not_cancellable`，不撒谎。
        super::typed::blocking::<crate::faces::files::files_write_face::FilesMkdir>("新建一个目录")
            .action(),
        super::typed::blocking::<crate::faces::files::files_write_face::FilesRename>(
            "重命名 / 在同一根目录内移动",
        )
        .action(),
        super::typed::blocking::<crate::faces::files::files_write_face::FilesDelete>(
            "删一组（文件 · 空目录 · 显式递归的整棵）",
        )
        .target(),
        super::typed::blocking::<crate::faces::files::files_write_face::FilesChmod>(
            "一组改成同一个 unix 权限位",
        )
        .target(),
        // 写面第七条：同根内复制。与上面五条同住一个模块、
        //   同一扇门、同档（同步文件 I/O，取消不掉）。它**不给 `Face` 添动词**：由 `O_EXCL` 新建 ＋
        //   换名 ＋ 删自己刚建的那一份拼出来（理由住 `files/write.rs::copy_entry`）。
        super::typed::blocking::<crate::faces::files::files_write_face::FilesCopy>(
            "同根内复制一组",
        )
        .action(),
        // 撤一组（复制 · 删除 · 改权限那三条带票的那一组）：只立旗，不碰盘。
        super::typed::asynchronous::<crate::faces::files::files_write_face::FilesBatchStop>(
            "取消一组复制 · 删除 · 修改权限操作",
        )
        .target(),
        // 本机后端代窗口跑一组（全过程照 `batch_core::run` 在本机后端）· 同名那一问的答：本体住 `control/files/batch_run.rs`。
        super::typed::asynchronous::<crate::control::files::batch_run::FilesBatchRun>(
            "本机后端代窗口跑一组（复制 · 删除 · 改权限 · 两台之间搬）",
        )
        .keyed("ticket"),
        super::typed::asynchronous::<crate::control::files::batch_run::FilesBatchAnswer>(
            "回答本机后端代为执行的批量操作中的同名冲突询问",
        )
        .action(),
        // 本机后端代窗口存大文本与拉图：窗口只截段装运，分块那一圈在 `control/files/text_relay.rs`。
        super::typed::asynchronous::<crate::control::files::text_relay::FilesTextPart>(
            "收一段要存的全文（体）",
        )
        .action(),
        super::typed::asynchronous::<crate::control::files::text_relay::FilesTextSave>(
            "全部内容已传完，保存到目标机器上的文件",
        )
        .action(),
        super::typed::asynchronous::<crate::control::files::text_relay::FilesPull>(
            "把目标机器上的一个文件拉取到本机后端（有大小上限）",
        )
        .target(),
        super::typed::asynchronous::<crate::control::files::text_relay::FilesPullPart>(
            "读取已拉取完成的文件中的一段（消息体）",
        )
        .reads(),
        // 解压：处理器住
        //   `files/extract.rs`，写经 `Face`。阻塞档（同步读包 ＋ 落盘）。
        super::typed::blocking::<crate::faces::files::files_write_face::FilesExtract>(
            "解压到一个新目录",
        )
        .action(),
        super::typed::blocking::<crate::faces::files::files_write_face::FilesWriteText>(
            "覆盖写一份已经在的普通文件",
        )
        .cas("expect"),
        // ── 删历史会话 ─────────────────────────
        //
        // 只收 sid（理由住 `files_session_face` 那一条的 `delete_session`）。阻塞档（同步文件 I/O）。
        super::typed::blocking::<crate::faces::files::files_session_face::FilesDeleteSession>(
            "删一份历史会话",
        )
        .target(),
        // 归档 · 取消归档：只收 sid，照那一家的归档面跑它那一条命令。阻塞档（等子进程）。
        super::typed::blocking::<crate::faces::files::files_session_face::FilesArchiveSession>(
            "归档一条会话",
        )
        .target(),
        super::typed::blocking::<crate::faces::files::files_session_face::FilesUnarchiveSession>(
            "取消归档一条会话",
        )
        .target(),
        // ── 上传的**提交** ──────────────────────
        //
        // 🔴 SFTP 缩成只做传输之后，上传只写暂存区（`~/.cc-monitor/staging/<key>.part`）；
        //   把它挪进用户目标的**那一下**在这里 —— 用户逐字「现在只允许后端的文件管理部分写文件」。
        //   处理器住 `files/commit.rs`，写经 `Face`。阻塞档：同步文件系统 I/O（路径解析的 `canonicalize` ＋ 改名）。
        // ── 存盘装不进一条请求行时：逐块进暂存区 ＋ 读回拼起来原地覆盖 ──────────
        //   同住 `files/commit.rs`，阻塞档理由同上一条。
        super::typed::blocking::<crate::faces::files::files_write_face::FilesStageChunk>(
            "存盘的一块进暂存区",
        )
        .action(),
        super::typed::blocking::<crate::faces::files::files_write_face::FilesCommitText>(
            "按块读回、拼起来、覆盖写",
        )
        .cas("expect"),
        super::typed::blocking::<crate::faces::files::files_write_face::FilesCommitUpload>(
            "把暂存区里一份传完的上传件挪进目标",
        )
        .action(),
        // ── 聊天附件：落点固定在会话工作目录下 `.ccm-attach/`（本体住 `files/commit/session_attachment.rs`，阻塞档理由同上传提交）──
        super::typed::blocking::<crate::faces::files::files_write_face::SessionAttachmentCheck>(
            "开始传输前查询一次：本条消息的各个附件是否接受（上限 · 目录 · 工作目录是否可写）",
        )
        .reads(),
        super::typed::blocking::<crate::faces::files::files_write_face::SessionAttachmentCommit>(
            "把暂存区里传完的一份落进会话工作目录下一个新的附件目录",
        )
        .keyed("key"),
        super::typed::blocking::<crate::faces::files::files_write_face::SessionAttachmentDrop>(
            "删除会话工作目录下的一个附件目录（草稿中移除的那个附件）",
        )
        .target(),
        // 两台之间复制一组：进度走本连接的应答通道（`files_batch` 帧）⇒ 帧面硬臂，在阻塞线程上做完再回。
        super::typed::frame_blocking::<crate::control::files::transfer_copy::TransferCopy>(
            "两台之间复制一组",
        )
        .action(),
        // 名单记在本连接名下、连接断了摘掉 ⇒ 要本连接的号 ⇒ 帧面硬臂（只在帧面：一次 exec 的进程交了也随它没了）；改盘上的 watch ⇒ 阻塞池。
        super::typed::frame_blocking::<crate::faces::files::files_face::FilesBrowse>(
            "告诉后端「这条连接现在在看哪几个目录」（各条连接的并集被盯着；连接断了摘掉它那份）",
        )
        .reads(),
        super::typed::blocking::<crate::faces::files::files_face::FilesIndexRebuild>(
            "重建常驻文件名索引：走一遍，做完返回",
        )
        .target(),
        // **按内容搜**：`{path, needle, ignore_ascii_case?, limit?}` ⇒ 命中的那几份（第一处命中那一行 ＋ 命中几行）
        //   ＋ 走了多少。**可撤** ⇒ 异步档：走那一趟放进阻塞线程池，`cancel` 丢掉这个 future 时守卫置取消位、那一趟随即停
        //   （`files/mod.rs::answer_grep_cancellable`）。纯读。
        super::typed::asynchronous::<crate::faces::files::files_face::FilesGrep>(
            "在一个目录底下按内容搜",
        )
        .reads(),
        super::typed::blocking::<crate::faces::files::files_face::FilesFind>("在常驻索引里查")
            .reads(),
        super::typed::blocking::<crate::faces::files::files_face::FilesIndexStatus>(
            "索引的新鲜度 / 条目数 / 常驻字节",
        )
        .reads(),
        super::typed::blocking::<crate::faces::files::files_face::FilesLs>("列一个目录的直接子项")
            .reads()
            .places(&[("", "files_ls")]),
        super::typed::blocking::<crate::faces::files::files_face::FilesStat>("一个路径的元数据")
            .reads(),
        // ── 窗口换走通道的那两问 ────────────────
        //
        // 🔴 **同一族（`files-read`）的第七、第八条，整族照旧纯读**：编辑器读一份文本 ·
        //   开窗前「那台机器的 home 在哪」。此前窗口为这两问各拨一条 SFTP（
        //   那张欠账表），现在经通道问后端 —— 窗口进程够后端**只剩通道**这一条路。
        // ⚠ `run` 与同族那六条逐字同形（名字从 `r.cmd` 来）；同在 `Run::Blocking`、同样取消不掉。
        super::typed::blocking::<crate::faces::files::files_face::FilesReadText>(
            "读一份文本进编辑器",
        )
        .reads(),
        // 读族第十条：按字节寻址分块读回（非 UTF-8 名的下载）。同族同形、同在阻塞档。
        super::typed::blocking::<crate::faces::files::files_face::FilesReadChunk>(
            "按字节寻址分块读回",
        )
        .reads(),
        // 读族第九条：算目录大小。与同族那几条逐字同形、同在阻塞档。
        super::typed::blocking::<crate::faces::files::files_face::FilesSize>("算一个目录有多大")
            .reads(),
        super::typed::blocking::<crate::faces::files::files_face::FilesHome>("后端这个用户的 home")
            .reads(),
        // 读族：落点那块盘比名字折不折大小写（本机后端 `transfer_copy` 查同名前问落点那台一次）。同族同形、同在阻塞档。
        super::typed::blocking::<crate::faces::files::files_face::FilesCase>(
            "这个目录所在的盘比名字折不折大小写",
        )
        .reads(),
        // 桌面文件窗口问菜单成品（寻址本机）：照桌面那张表判，不碰盘；同族同形、同在阻塞档。
        super::typed::blocking::<crate::faces::files::files_face::FilesMenu>(
            "选中这些项时桌面端菜单的视图数据",
        )
        .reads(),
        // 书签归这台后端（`control/files/bookmarks.rs`，`~/.cc-monitor/bookmarks.json`）：文件窗口与手机按机器名问，本机与远端同一形。
        //   读—改—写在跨进程锁里、原子写 ⇒ 阻塞档（同步文件 I/O），只要写句柄。
        super::typed::blocking::<crate::faces::files::bookmarks_face::BookmarksReadCmd>(
            "本机的书签",
        )
        .reads(),
        super::typed::blocking::<crate::faces::files::bookmarks_face::BookmarksEditCmd>(
            "切换 · 删 · 加几条书签，回改完的整份",
        )
        .action(),
    ],
};

// 文件窗口读的那几条回包的线上字节钉在夹具里（换形前后逐字节比）。
#[cfg(test)]
#[path = "../../../../../tests/backend/stream/file_manager_wire_tests.rs"]
mod wire_tests;

/// 本功能那几份 agent skill 各归哪几条帧命令（别的功能登的命令归进本功能的 skill 也写在这里），接着本功能登的不进任何 skill 的那几条。
/// 登记处的去处表 `AUDIENCE` 照 `FEATURES` 的先后把各功能这一份拼平；一条命令在全表里恰好一行（`skill_map_tests` 钉）。
const AUDIENCE: &[crate::wire::spec::AudienceRow] = &[
    (
        super::Audience::Skill(crate::faces::files::skill::FILES.name),
        &[
            "files-create",
            "files-mkdir",
            "files-rename",
            "files-delete",
            "files-chmod",
            "files-copy",
            "files-pull",
            "files-extract",
            "files-write-text",
            "files-delete-session",
            "files-archive-session",
            "files-unarchive-session",
            "transfer-copy",
            "files-grep",
            "files-find",
            "files-index-status",
            "files-ls",
            "files-stat",
            "files-read-text",
            "files-size",
            "files-home",
        ],
    ),
    (
        super::Audience::NoSkill,
        &[
            "files-batch-stop",
            "files-batch-run",
            "files-batch-answer",
            "files-text-part",
            "files-text-save",
            "files-pull-part",
            "files-stage-chunk",
            "files-commit-text",
            "files-commit-upload",
            "session-attachment-check",
            "session-attachment-commit",
            "session-attachment-drop",
            "files-browse",
            "files-index-rebuild",
            "files-read-chunk",
            "files-case",
            "files-menu",
            "bookmarks-read",
            "bookmarks-edit",
        ],
    ),
];
