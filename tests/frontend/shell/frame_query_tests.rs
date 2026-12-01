//! 只读查询走长连接的判据（monitor 侧）。

use super::*;
use serde_json::json;

/// 搬上帧面的 CLI 子命令 → 帧命令。左列那几条已从后端删掉（后端 `stream/cli_tests.rs` 的 `RETIRED_ONESHOTS` 逐条问 `is_subcommand` 钉着），右列是今天的帧命令。
const MOVED: &[(&str, &str)] = &[
    ("--read-session", "history-read"),
    ("--read-session-tail", "history-tail"),
    ("--search", "history-search"),
    ("--list-accounts", "accounts-list"),
    // 骨架索引与大纲清单：每开一个大会话就要一次（不是「点一次才发一次」）。
    //   `--read-session-from-offset` 的另一形（`--until`，按区间取正文）早就走 `history-read` ——
    //   两形都上了帧面，这个子命令从此一条拨号都不剩。
    ("--read-session-from-offset", "history-index"),
    ("--list-user-inputs", "history-user-inputs"),
    // 会话内查找（Ctrl+F）：同一个处境（新子命令、此前在远端逐次拨号），一起上帧面。
    ("--find-in-session", "history-find"),
];

/// **生在帧面上**的只读查询：交给后端只读宿主（`read_face::answer`），但**没有**
/// 一个被它替掉的逐次拨号子命令（与 [`MOVED`] 那几条的来历不同）。判据的一侧：
/// `MOVED` 右列 ∪ 本表 == 后端真登记给只读宿主的那几条。
const BORN_ON_FRAME: &[&str] = &[
    // resume 之前问「这条会话的记录还在不在」（monitor 这一侧不再发它：界面经通道直接问）。
    "history-record",
    // 按行号取回一段（没接骨架的会话丢掉的正文从这里要回来）。
    "history-lines",
    // 按引用取回一张图（记录里的图片块只带引用，画到那一格才问）。
    "history-image",
    // 会话事实出成品（分叉血缘 · 改动文件集 · agent 列表 · 最新 usage）。
    //   此前是前端 `onLine` 旁路自己攒的，没有被替掉的拨号子命令；monitor 这一侧从不发它（界面经通道直接问）。
    "history-facts",
    // 主线外清单的冷读（界面经通道直接问；monitor 这一侧从不发它）。
    "history-branch",
    // 一轮的摘要（过程行 · 刻度 · 大纲同源；界面经通道直接问，monitor 这一侧从不发它）。
    "history-turns",
    // 那台后端自己的 stderr 诊断文件尾部（设置页「日志」经通道直接问；monitor 这一侧从不发它）。
    "backend-log",
    // 记录解释进后端之后生在帧面上的两条（界面经通道直接问；monitor 这一侧从不发它们）。
    "history-page",
    "drift-report",
    // 问到各台搜一遍、合一份（本机后端自己扇出 · 合并排序；界面经通道直接问，monitor 这一侧从不发它）。
    "history-search-merge",
    // 按运行读一个子运行的记录（替掉按目录 ＋ 描述 ＋ 时间戳挑的那一条与它的列候选子命令；界面经通道直接问）。
    "history-run",
    // 停 / 重启 / 更新 / 卸载之前会打断什么（这台的活会话 ＋ 通往那台的转发；界面经通道问那台与本机，monitor 这一侧从不发它）。
    "machine-interrupts",
    // 这台上需手动的会话清单（一次问一台）· 各台的合成一个先后（本机后端自己问到各台再排）：界面 / 别的后端经通道直接问，monitor 这一侧从不发它们。
    "sessions-needs",
    "sessions-needs-merge",
];

// 这里原先还有一张「仍拨号」的表（C4c 起零条）—— 逐次拨号那条路删了，表随之摘掉。

fn sorted(v: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut v: Vec<String> = v.into_iter().collect();
    v.sort();
    v
}

/// 后端命令表各族生产段里的每一块 `CommandSpec`：`(帧命令名, 那一块的原文)`（**从后端源码数**，逐族切）。
/// 抽成一处：下面两条判据（交给只读宿主的那几条 · 全部登记的帧命令）共用同一个切法。
fn backend_command_blocks() -> Vec<(String, String)> {
    let families = guard_core::addr::backend_registry_sources();
    let mut blocks: Vec<(String, String)> = families
        .iter()
        .flat_map(|(_, prod)| prod.split("CommandSpec {").skip(1))
        .filter_map(|blk| {
            let at = blk.find("name: \"")? + "name: \"".len();
            Some((blk[at..].split('"').next()?.to_string(), blk.to_string()))
        })
        .collect();
    // typed 那几行（`typed::blocking::<路径>()` · `typed::asynchronous::<路径>()` · 帧面硬臂那两档）：名字从那个类型住的文件里
    //   `impl Command for <类型>` 那一段的 `const NAME` 读；块 ＝ 那一行本身（点着它的家）。
    for (_, prod) in &families {
        for ctor in [
            "typed::blocking::<",
            "typed::asynchronous::<",
            "typed::frame::<",
            "typed::frame_blocking::<",
        ] {
            for (at, _) in prod.match_indices(ctor) {
                let rest = &prod[at + ctor.len()..];
                let path = &rest[..rest.find('>').expect("typed 那一行没收尾")];
                let segs: Vec<&str> = path
                    .split(':')
                    .filter(|s| !s.is_empty() && *s != "crate")
                    .collect();
                let (ty, module) = segs.split_last().expect("typed 那一行没有类型名");
                let backend =
                    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../backend");
                // 模块路径 == 住址：模块住 `<路径>.rs` 或 `<路径>/mod.rs`。
                let base = backend.join(module.join("/"));
                let file = [base.with_extension("rs"), base.join("mod.rs")]
                    .into_iter()
                    .find(|p| p.is_file())
                    .unwrap_or_else(|| panic!("找不到 `{}` 那个模块的文件", module.join("::")));
                let src = std::fs::read_to_string(&file)
                    .unwrap_or_else(|e| panic!("读不到 `{}`：{e}", file.display()));
                let name = guard_core::typed_command_name(&src, ty).unwrap_or_else(|| {
                    panic!("`{}` 里没有 `impl Command for {ty}`", file.display())
                });
                blocks.push((name, format!("{ctor}{path}>()")));
            }
        }
    }
    blocks
}

/// 后端 `stream/inbound/` 生产段里把活交给 `read_face::answer` 的帧命令名（**从后端源码数**）。
fn backend_read_face_commands() -> Vec<String> {
    let got: Vec<String> = backend_command_blocks()
        .into_iter()
        // 全文搜索那两条、读一份会话记录的那几条成了 typed 命令，只读宿主是 `faces/sessions/history/search_face.rs` · `faces/sessions/history/history_face.rs`（第 8 批从 `read_face` 分出去）；
        //   `backend-log` 成了 typed，类型仍住 `faces/sessions/record/read_face.rs`。
        .filter(|(_, blk)| {
            blk.contains("read_face::answer")
                || (blk.starts_with("typed::")
                    && (blk.contains("faces::sessions::history::search_face::")
                        || blk.contains("faces::sessions::history::history_face::")
                        || blk.contains("faces::sessions::record::read_face::")))
        })
        .map(|(name, _)| name)
        .collect();
    assert!(!got.is_empty(), "从后端源码一条都没数到 —— 抽取坏了");
    sorted(got)
}

/// ★ 两向相等：[`MOVED`] 右列 ∪ [`BORN_ON_FRAME`] == 后端真登记、交给只读宿主的那几条。
#[test]
fn the_moved_table_is_what_the_backend_registers() {
    let right = sorted(
        MOVED
            .iter()
            .map(|(_, c)| c.to_string())
            .chain(BORN_ON_FRAME.iter().map(|c| c.to_string())),
    );
    assert_eq!(
        right,
        backend_read_face_commands(),
        "monitor 这边以为搬上去的帧命令，与后端真登记的对不上"
    );
}

/// ★**逐次拨号那条路不存在了**（零命中 ＋ 正控）。
///
/// 守的要求：「逐次拨号那条路删，同拍动 `subagent.rs` 的回落」。原先这里两条判据钉「那条路只放行登记表 ＋ 先问后拨」——
/// 那张表 C4c 起是空的，路本身删了 ⇒ 改钉「它在 monitor 生产段里一个标识符都不剩」：
/// 函数名 · 闸门名 · 放行表名，按**整词**、剥注释之后数（注释不算）。
/// 正控：同一识别器在同一份语料上认得出今天真在的出口 `run_routed`（识别器没瞎）。
#[test]
fn the_dial_per_query_path_is_gone() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut corpus = String::new();
    let mut files = 0usize;
    for (_, src) in guard_core::scan_tree_excluding(&root, &["rs"], &[]) {
        files += 1;
        let prod = guard_core::production_code(&src);
        corpus.push_str(&guard_core::strip_trailing_comments(
            &guard_core::strip_comment_lines(&prod),
        ));
        corpus.push('\n');
    }
    assert!(files > 100, "只扫到 {files} 份 monitor 源码 —— 遍历坏了");
    let dead = [
        ["run", "list", "query"].join("_"),
        ["dial", "allowed"].join("_"),
        ["STILL", "DIALED"].join("_"),
    ];
    for name in &dead {
        assert!(
            !guard_core::contains_word(&corpus, name),
            "`{name}` 又出现在 monitor 生产段里 —— 逐次拨号那条路（或它的闸门 / 放行表）回来了"
        );
    }
    assert!(
        guard_core::contains_word(&corpus, "read_page"),
        "正控失败：识别器在同一份语料上认不出帧面出口 `read_page` —— 上面的零命中不可信"
    );
}

// ════════════════════════════════════════════════════════════════════════════
// 八条里哪几条已经**只走通道**（主界面经 `src/comms/inward/chan.ts`）
// ════════════════════════════════════════════════════════════════════════════

/// 已迁到通道的帧命令：前端经通道（`callTyped(origin, "<op>", …)`）直接问那台后端，monitor 那一跳只搬字节。
/// 迁的判准只有一条：迁过去之后，**那条应答的解释只有一个家**。
const CHANNELED: &[(&str, &str)] = &[
    // 会话读面那三条：**解释挪进后端、直接出成品**（`read_face.rs`），monitor 那一份
    //   「核头尾、剥行、失败分档」删了；界面经 `src/frontend/ui/features/sessions/session-reads.ts` 问，本机与远端同一条路。
    (
        "history-index",
        "后端出成品 `{from, end, rows}`；行本身前端不解释（`SkeletonFacts`）；monitor 那份核头尾删了",
    ),
    (
        "history-user-inputs",
        "后端出成品 `{from, end, entries}`；「什么算一条用户输入」只住后端，失败分档只住 `session-reads.ts::failureOf`",
    ),
    (
        "history-find",
        "后端出成品 `{total, hits}`；命中口径只住后端（`search_query` ＋ `search_rules` · 适配层记录文本），monitor 那份核头尾删了",
    ),
    // 账号域那一条（账号域读自己那台的 apikey 表、规则搬进 `acct-core`、agent 随请求带）。
    (
        "accounts-list",
        "后端出成品 `{meta, accounts, notice}`，并上**那台机器自己**那份 apikey 表（`acct_core::apikey_routed_subset`）；\
         monitor 那份行解析 / 降级说明 / 本机并表删了，界面经 `src/frontend/ui/features/accounts/account-reads.ts::fetchAccounts` 按生成类型问，本机与远端同一条路",
    ),
];

/// **帧面只读查询那一族之外**、同样改成「前端经通道直接问、后端出成品」的帧命令 ——
/// `(帧命令, 为什么迁、迁了之后解释住哪)`。它们不在 [`MOVED`] 里（不是 `C1` 那一族），但前端 `chan.call` 的
/// 操作名集合要把它们算进来：下面那条两向判据的「前端那一侧」== [`CHANNELED`] ⊔ 本表。
/// 每一条还要**真的**是后端登记的帧命令（从后端 `stream/inbound/` 生产段数，异源）、monitor 生产段里**零**字面量。
const CHANNELED_ELSEWHERE: &[(&str, &str)] = &[
    // 远端后端的装 · 卸（`src/frontend/ui/features/machines/backend-deploy.ts`）：整趟在本机后端，界面只交那台的名字。
    ("deploy-install", "取代壳那条 Tauri 命令（壳转交它带着的槽、拼 Keep 那一句）"),
    ("deploy-uninstall", "取代壳那条 Tauri 命令（壳转交它带着的槽）"),
    // 插件开关（`src/frontend/ui/ui-feature.ts` 问本机 · `src/frontend/ui/settings/features-page.ts` 问那台）：开着哪几个 · 改开关都在那台后端判、写、出句子。
    ("features-matrix", "新帧命令：各台各插件开没开（编进来的清单 ＋ 那台的状态，后端拼成品）；界面问 `<local>`、照它摆"),
    ("features-set", "新帧命令：改一台的插件开关（判能不能关 · 写 · 那一句都在那台后端）；「插件」页只排版"),
    // 别名页最上那一句（`src/frontend/ui/features/sessions/launch/alias-reads.ts::readCcmOnPath`）：终端里敲 ccm 走到哪由那台后端现问、判、出句子。
    ("ccm-probe", "取代本机那条 Tauri 命令（壳自己起登录 shell 探 PATH、判、写那句话）；本机远端同一问"),
    ("ccm-user-path", "取代本机那三条 Tauri 命令（壳自己起 PowerShell 读 / 改用户级 PATH、拼那句话）"),
    // 历史页的平铺清单（`src/frontend/ui/features/sessions/history/history-list-reads.ts`）：本机后端出成品（判活 · 每行能做什么 · 分组 · 搜标题），远端经它问那台。
    ("history-list", "新帧命令：一台的全部会话一次给（`history_list.rs`），界面问 `<local>`、远端带 `origin`；取代按项目逐个展开的那两问"),
    // 历史页那一列（`src/frontend/ui/features/sessions/history/history-list-reads.ts::fetchBrowse`）：几台在本机后端并成一列、按看得见的那一窗答。
    ("history-browse", "新帧命令：几台的清单在本机后端并成一列（`history_browse.rs`），界面只问 `<local>` 看得见的那一窗；取代界面里逐台问、按 `at` 并"),
    // 额度与轮换（`src/frontend/ui/features/accounts/quota/quota-reads.ts`）：额度账 · 轮换都是那台后端账号域自己的状态，monitor 从没有过这几条命令。
    ("plan-list", "新帧命令：这台的 pb 工作区与仓库（找 pb · 跑 pb dump 在后端）；计划页只排版"),
    ("plan-read", "新帧命令：一个工作区的成品（负责人 / signer 对到会话 · 要你看四种 · 认可与退回的状态都在后端）；计划页只排版"),
    ("plan-refs", "新帧命令：会话正文里认出的编号与标题（认片 ＋ `pb dump --refs` 在后端）；界面只照处排版"),
    ("plan-cell-view", "新帧命令：一个节点的 agent 视角（pb 原样那一段）；计划页详情折着的那一段只排版"),
    ("plan-ack", "新帧命令：认可一条需手动（只记在 cc-monitor，键带条目版本，后端判）；计划页那一条只排版"),
    ("plan-unack", "新帧命令：撤掉认可（toast［撤销］那一下）；计划页只排版"),
    ("plan-return", "新帧命令：把人的话送给负责那一格的会话（拼行 · 判能不能送 · 送字 · 记已退回都在后端）；退回框只排版"),
    ("plan-ask", "新帧命令：问图开框前那一问（框顶那一句 · 开口那句 · 预选哪条别名 · 记问图用的那条都在后端）；问图框只排版"),
    ("plan-command", "新帧命令：以人的身份代敲 pb 的 continue · pause · adopt · render · repo（退出码与 pb 那一句在后端认）；计划页开关 ·［接过仓库…］·［整张图］· 新计划框［新建］只排版"),
    ("plan-new", "新帧命令：新计划框问的那一份（pb dump --domains · 落在哪 · 撞没撞上已有的一片 · 那一行 pb repo 都在后端）；新计划框只排版"),
    ("plan-pb-check", "新帧命令：一个路径能不能当 pb 用（起 pb 看在后端，那一句后端写）；设置里 pb 路径那一行只排版"),
    ("status-line-preview", "新帧命令：托管终端状态行模板的预览（那一行 · 认不出的那一句 · 字段表都在后端写）；设置里状态行那一格只排版"),
    // 登录抽屉（`src/frontend/ui/features/accounts/login-reads.ts`）：在 app 里登录，判 · 拼句 · 还能怎么办（`again`）都在那台后端。
    ("login-start", "帧命令（内建档，跟着发起它的那条连接走）：起一趟登录，回登录链接 · 粘什么 · 会不会自己登完；登录抽屉只排版"),
    ("login-finish", "帧命令：把登录页给的那一段交给那份作业；失败的 `data.again` 由后端定，登录抽屉照它画"),
    ("login-cancel", "帧命令：撤掉那一趟登录（抽屉关的那一下）"),
    ("login-out", "帧命令：那个号退出登录（照那一家声明的退出那一形，回包带后端写好的那一句）"),
    ("login-status", "帧命令：读那个号此刻登没登（照那一家声明的状态那一形，回包带后端写好的那一句）"),
    ("quota-read", "新帧命令：那台的额度账 ＋ 显示态（判在后端）；界面状态栏按钮 · 悬停卡 · 账号面板只排版"),
    ("prefs-read", "帧命令：那台的偏好（启动命令 · 每号模型 · 上限表住那台的 prefs.json），账号页 · 起会话框只读它"),
    ("prefs-set", "帧命令：改那台的偏好（值域在那台写口判），账号页的模型下拉经它存"),
    ("machines-read", "帧命令：这一端的机器表住本机后端（machines.json），壳照它起停远端流、设置页只读它"),
    ("machine-read", "帧命令：远端各台的状态成品住本机后端（`deploy::machine` 判），设置页 · 主窗口接上时整份问一次、之后照 `changed {machine}` 换"),
    ("machine-find", "新帧命令：命令面板打的字是不是恰好一台（名字 · 本机 · ssh 配置的 Host · 第几条，认法在本机后端）；面板只排版"),
    ("machine-menu", "新帧命令：那台此刻能做的几样（头是机器状态成品，哪样灰、灰着说什么在本机后端写）；命令面板那一块只排版"),
    ("machines-try", "帧命令：机器表那一道过不过（判准只在本机后端），添加机器框 · 机器卡边打边问"),
    ("machines-set", "帧命令：改机器表（按键认那一台），设置页存"),
    ("host-keys-forget", "帧命令：忘掉一台记下的主机指纹（拨号核心那份库住本机后端），机器卡［忘记…］· 比对框里信那一枚"),
    ("rotation-view", "typed 帧命令：一个会话此刻的轮换（开会话的号 · 在用的号 · 这一判 · 推演，都由后端跑策略）；会话面板只排版"),
    ("session-account", "typed 帧命令：会话的号那一份成品，一台一问、问几条回几份（用哪个号 · 从哪个号换来 · 用量 · 悬停卡 · 与默认号比 · 徽章，都由会话那台判好写好）；状态栏按钮 · 号徽章只照画"),
    ("compose-hint", "typed 帧命令：输入框打的那几个字 ⇒ 补全列表与 ↑ 翻到的那一句（过滤 · 排序 · 开不开都在后端）；`compose-complete.ts` 只照摆"),
    ("rotation-strategies", "typed 帧命令：那台的策略目录（标题 ＝ 文件名 · 说明 · 谁在用 · 新会话用哪份），下拉只排版"),
    ("rotation-settings", "typed 帧命令：设置页改一格、当场存成那份的新版（照策略的声明校验 · 版本冲突由后端判）"),
    ("rotation-plan", "typed 帧命令：这台用哪份策略（null ⇒ 不轮换；同一份再设 ＝ 载入新版），设置页「本机用」与「载入新版」都交它"),
    ("rotation-join", "typed 帧命令：会话进哪个池子（会话面板「轮换」那一格：不轮换 · 本机池 · 自己一份）"),
    ("rotation-temp", "typed 帧命令：会话侧的临时动作（拖出来的「接下来先用谁」· 先不用的号）"),
    ("rotation-use-now", "typed 帧命令：立即换到某个号（事实上发不出去由后端拦、说原因）"),
    ("rotation-strategy-add", "typed 帧命令：从文件添加一份策略（文件名写法 · 重名 · 读不懂由后端判）"),
    ("rotation-strategy-copy", "typed 帧命令：复制一份策略"),
    ("rotation-strategy-rename", "typed 帧命令：改文件名（指着它的会话一起改过去）"),
    ("rotation-strategy-delete", "typed 帧命令：删一份策略（有会话在用由后端拒）"),
    ("rotation-strategy-tz", "typed 帧命令：给策略设时区（只重写设置块里的 tz · 版本冲突由后端判）"),
    ("rotation-strategy-rewrite", "typed 帧命令：照编辑器重写一份策略（说明与代码换成编辑器的、设置值原样留 · 版本冲突由后端判）"),
    // tab 栏单个菜单（`src/frontend/ui/features/sessions/sessions-where.ts`）：一台一次、那台逐个判逐个答，monitor 从没有过这条命令。
    (
        "sessions-where",
        "新帧命令：这几个会话各在哪个 tmux 会话里（单个菜单亮哪几项 · 重启切换 · 分叉都问它），判在那台后端",
    ),
    // 设置「扩展」页（`src/frontend/ui/features/assets/ext-reads.ts`）：表 · 装（本机后端当枢纽）· 卸（问被卸那台），判定全在后端。
    (
        "ext-note-set",
        "界面直问本机后端：用户写的备注记进它的资产目录（自己那一格），随目录同步到别的后端",
    ),
    (
        "ext-list",
        "界面直问本机后端：各台目录合成「条目 × 机器」，每格的态与唯一那个按钮都是后端判的，线上不带摘要",
    ),
    (
        "ext-hub-preview",
        "只问本机一次：本机后端向来源那台取、交被写那台判，拼成确认卡（带两头的记号）",
    ),
    (
        "ext-hub-apply",
        "只问本机一次：两头再看一次、记号对不上 ⇒ `stale` 零写；对得上才交被写那台写",
    ),
    (
        "ext-uninstall-preview",
        "问被卸的那一台：装记录里有 ⇒ 按记录撤；没有 ⇒ 卡上说先备份再删",
    ),
    (
        "ext-uninstall-apply",
        "问被卸的那一台：记号对不上 ⇒ `stale` 零写；判 · 删 · 摘记录都在那台",
    ),
    // 「文件与数据 → 改过的用户文件」那一行的［撤回］（`src/frontend/ui/features/machines/footprint/settings/data-page.ts`）。
    (
        "mcp-project-revert",
        "问那份文件所在的那一台：cc-monitor 改过之后又被改过 ⇒ `stale` 零写；原文在那台装记录里，判 · 写回 · 摘记录都在那台",
    ),
    (
        "mcp-project-forget",
        "问那份文件所在的那一台：之后又被改过、撤不回的那一行不再列出，只摘那台装记录里那一格，文件不碰",
    ),
    // 会话正文那几条里生在帧面上的（不是 `C1` 那一族的换壳）：界面经 `src/frontend/ui/features/sessions/record/record-reads.ts` 直问。
    (
        "history-page",
        "按字节分页读、出记录行（骨架按偏移取一段：主窗口 tab 与查看器）：编号 · 进不进界面 · `cwd` 都是后端给的，要哪几格由界面交的声明（`view`）定",
    ),
    (
        "history-lines",
        "按行号取回一段：后端出记录行（原先回原文、monitor 解析）",
    ),
    (
        "history-image",
        "按引用取回一张图：记录行上线只带引用（类型 · 字节数 · 哪一行 · 第几张），人贴的图画到那一格时界面直问",
    ),
    (
        "drift-report",
        "那台后端的漂移账（看不懂的记录类型）：看不懂的那一刻在场的是那台后端，成品 `{faces}`；monitor 只留它天生观测的两面",
    ),
    (
        "history-run",
        "一个子运行的记录，按运行读（父记录 ＋ 子运行 ‖ 派出它的工具调用）：子运行住哪、哪条属于谁都问那台后端的适配层，成品 `{run, path, rows, end, more}`",
    ),
    (
        "ssh-config-import",
        "批量导入预览：逐个 `ssh -G` ＋ 聚合都在后端（`dial/ssh_config.rs::aggregate_ssh_hosts`），成品 `{groups}`；前端按形状收",
    ),
    // 测试连接：monitor 那条 Tauri 命令与它手里那份探针退役，本机后端组请求、拨一次、回结局。
    (
        "remote-probe",
        "测试连接：界面交表单那一台（＋ 已保存的同名那一份 · 跳板），后端 `dial/probe.rs` 出结局；前端 `src/frontend/ui/features/machines/remote-probe.ts` 按生成类型问、收进度帧",
    ),
    // 「终端」视图那张名单：本机后端问到各台、合成一份（行 · 字 · 筛选的数都写好）。
    (
        "terminals-board",
        "「终端」视图那张名单：本机后端 `faces/sessions/terminals/terminals_board_face.rs` 问到各台的 `terminals-board-here`、合成一份（成品也住那里）；前端 `src/frontend/ui/features/sessions/terminals/terminals-board-reads.ts` 原样交给视图",
    ),
    // 一批会话跨几台：本机后端按台分组做、合好那一句。
    (
        "sessions-batch",
        "多选批量停：本机后端 `faces/sessions/launch/sessions_batch_face.rs` 本机那一组同进程停、别的台问它自己那一组，照原序合好那一句（合句住 `batch_core::sessions`）；前端 `src/frontend/ui/features/sessions/launch/tab-batch-run.ts` 交一条、`end-confirm.ts::sayReply` 照摆",
    ),
    // 监控板版面：本机后端问到各台、合成一份（组序 · 组头 · 组内先后 · 顶上那一句都写好）。
    (
        "monitor-board",
        "监控板版面：本机后端 `faces/sessions/monitor_board_face.rs` 问到各台的 `monitor-board-here`、合成一份（成品也住那里）；前端 `src/frontend/ui/features/sessions/monitor-board-reads.ts` 原样交给视图",
    ),
    // 终端名单：那台后端出成品（与宿主无关的句柄）；只有 tmux 名在手的那一方先按名字认出那一行。
    (
        "terminals-list",
        "那台的终端名单：后端 `control/sessions/terminals/mod.rs` 出成品（typed，形状住 `control/sessions/terminals/terminals_wire.rs`）；前端 `src/frontend/ui/features/sessions/terminals/terminal-reads.ts` 挑它要的那几格",
    ),
    // 终端页送字送键：能不能送（身份门 · 画面指纹）全在那台后端判，前端只照回话说。
    (
        "terminal-input",
        "往那个终端送一段字 / 一颗键：后端 `control/sessions/terminals/mod.rs::input_on` 过身份门、比画面指纹、回 `delivered` · `unsure` · `refused ＋ why`；\
         前端 `src/frontend/ui/features/sessions/terminals/terminal-reads.ts::sendToTerminal` 问、底部抽屉终端页 `terminal-page.ts` 按回话说一句",
    ),
    // 终端实时预览三条：订阅 · 回执 · 退订（画面帧走那条流连接的应答通道，壳转进 `terminal-screen/<票>`）。
    (
        "terminal-follow",
        "订那个终端的实时画面：后端 `control/sessions/terminals/terminal_follow.rs` 起 tmux 控制模式客户端、有变化推一整屏（一帧在途）；\
         前端 `src/frontend/ui/features/sessions/terminals/terminal-follow.ts` 先订流再发它，收一屏交终端页画",
    ),
    (
        "terminal-follow-ack",
        "第几帧画完了（两次至少隔 100 ms）：后端收到才推下一帧；前端 `terminal-follow.ts` 发",
    ),
    // `terminal-unfollow` 不在这里：界面不发它（撤流即可），由 monitor 替界面发 —— 见 [`SENT_BY_MONITOR_ONLY`]。
    // 问到各台搜一遍、合一份：本机后端自己扇出（别的台经 `--resident-call` 问它的常驻 `history-search`）、合并排序（`face_core::search::merge`）。
    (
        "history-search-merge",
        "本机后端问到各台的 `history-search`、合一份：`src/backend/faces/sessions/history/search_face.rs::merge_with`（`face_core::search::merge`）；\
         前端 `src/frontend/ui/features/sessions/history/views/history-search.ts` 问，monitor 这一侧零发送点",
    ),
    // 开终端那一行：ssh 外壳由本机后端渲（monitor 只开窗）。
    (
        "terminal-ssh",
        "开终端那一行（`ssh -t …` 外壳 ＋ PowerShell 载荷）：本机后端 `dial/terminal.rs` 渲（组请求走 `ssh-dial/machine.rs::request`）；\
         前端 `src/frontend/ui/features/sessions/terminals/terminal-open.ts` 与文件窗口 `filewin/shell.rs::open_terminal_here` 问，monitor 那一侧只开窗",
    ),
    // 端口转发三条：monitor 那三条 Tauri 命令与它手里的转发账退役，账住本机常驻后端。
    (
        "forward-list",
        "列转发：后端 `dial/forwards.rs::list_with` 出成品 `{forwards}`；前端 `src/frontend/ui/features/machines/port-forward-reads.ts` 按恰好的键集合收",
    ),
    (
        "forward-start",
        "起一条转发：后端查自己的可达表、开 `use: forward` 链路、等 ack 才进账（`dial/forwards.rs::start_with`）；monitor 零转发账",
    ),
    (
        "forward-stop",
        "停一条转发：后端从账上摘掉 ⇒ 链路被收、本地口放掉（`dial/forwards.rs::stop_with`）",
    ),
    // 起会话 · 恢复 · 接回（新建框 · 账号页登录同一问）：全产品一个请求，判定 · 渲那一行都在那台后端。
    (
        "session-open",
        "后端出成品 `{landed, session, line, sid, agent, cwd, account, note, prompt}`（`control/sessions/launch/session_open.rs`）；前端 `src/frontend/ui/features/sessions/launch/session-open.ts` 问、回包按 typed 的类型收，\
         照 `landed` 开那一行；monitor 这一侧零发送点",
    ),
    (
        "session-arrive",
        "等起好的会话报到：后端认（`observe/arrivals.rs`，认的是会话流那一帧 `session_added`）、没见到那一句与那一屏原话后端写（`control/sessions/session_arrive.rs`）；\
         前端 `session-open.ts` · 占位标签页 `launch-slot.ts` 把回包里那一问原样交回；monitor 这一侧零发送点",
    ),
    // 删会话 · 分叉：两件改世界的事本来就在那台后端，monitor 只剩转交 ⇒ 转交删了，界面直接说。
    (
        "files-delete-session",
        "后端出成品 `{path}`（只收 sid，落点由那台后端按 sid 找）；前端 `src/frontend/ui/features/sessions/session-writes.ts::deleteSession` 问、按恰好的键集合收，\
         monitor 这一侧零发送点（门那一问 `Door::delete_session` 删了）",
    ),
    // 归档 · 取消归档：照那一家的归档面跑它那一条命令，都在那台后端。
    (
        "files-archive-session",
        "后端照那一家的归档面跑那一条命令、读退出码（`files_session_face.rs`，只收 sid，回包空）；前端 `session-writes.ts::archiveSession` 问，monitor 这一侧零发送点",
    ),
    (
        "files-unarchive-session",
        "同 `files-archive-session`，跑取消归档那一条；前端 `session-writes.ts::unarchiveSession` 问，monitor 这一侧零发送点",
    ),
    // 起新会话框的两问读数（起的那一问是上面的 `session-open`；分叉随它写，界面不单独问 `session-fork`）。
    (
        "session-open-facts",
        "后端出成品 `{recent, tmux, agents, fork}`（`faces/sessions/launch/session_open_face.rs`，只读）；前端 `new-session-reads.ts::askFacts` 问、回包按 typed 的类型收（形状由握手指纹管），monitor 这一侧零发送点",
    ),
    (
        "session-open-dir",
        "typed：后端出成品 `DirChecked`（`faces/sessions/launch/session_open_face.rs::SessionOpenDir`，只读）；前端 `new-session-reads.ts::askDir` 按类型问，monitor 这一侧零发送点",
    ),
    // 起一组会话：补足的样子与照补足起都在那台后端（`control/sessions/session_set.rs`），连同界面照摆的几句。
    (
        "set-plan",
        "typed：后端出成品 `SetPlan`（每行已有 · 再起 · 组名 · 起不了的原因 · 写好的几句，只读）；前端 `set-reads.ts::planSet` 按类型问，monitor 这一侧零发送点",
    ),
    (
        "set-launch",
        "typed：后端照补足逐条走 `session-open` 起、起之前写好组注解，回 `SetLaunched`（连起完那一句）；前端 `set-reads.ts::launchSet` 按类型问，monitor 这一侧零发送点",
    ),
    // 聊天附件（终端面板输入行那一排）：那一圈由本机后端编排（`control/sessions/record/attach_upload.rs`，它问会话那台 `session-attachment-*` · `files-stage-chunk`），界面只交名单、照推来的那一排画。
    (
        "attach-draft-put",
        "typed：往草稿那一排加几份（壳放进本机暂存区的那条路径），本机后端照 `chunk_core::attach` 编排、回那一排；前端 `attach-draft.ts` 按类型问，monitor 这一侧零发送点",
    ),
    (
        "attach-draft-drop",
        "typed：✕ 草稿那一排的一份；前端 `attach-draft.ts` 按类型问，monitor 这一侧零发送点",
    ),
    (
        "attach-draft-retry",
        "typed：［重试］草稿那一排；前端 `attach-draft.ts` 按类型问，monitor 这一侧零发送点",
    ),
    (
        "attach-draft-take",
        "typed：送出那一下要编号（全落好了才给）；前端 `attach-draft.ts` 按类型问，monitor 这一侧零发送点",
    ),
    (
        "attach-draft-view",
        "typed：草稿那一排此刻的样子（推的那一帧没带体时重问）；前端 `attach-draft.ts` 按类型问，monitor 这一侧零发送点",
    ),
    (
        "session-queue-cancel",
        "typed：撤队里一条（哪一端投的都撤得了），回撤完的整份名单；前端 `session-queue.ts` 按类型问，monitor 这一侧零发送点",
    ),
    // 待发：本机后端那张待发桌子（`control/sessions/record/outbox_desk.rs`）铸编号 · 交那台 `session-queue-put` · 落盘 · 撤，界面只订成品、交这几条。
    (
        "outbox-say",
        "typed：说一句交给待发桌子，回那一句这一次的结局 `OutboxEnd`；前端 `session-queue.ts::CHANNEL_OUTBOX` 按类型问，monitor 这一侧零发送点",
    ),
    (
        "outbox-withdraw",
        "typed：撤待发里那一句，回 `OutboxWithdrawn`；前端 `session-queue.ts::CHANNEL_OUTBOX` 按类型问，monitor 这一侧零发送点",
    ),
    (
        "outbox-view",
        "typed：一条会话此刻的待发成品 `OutboxShown`（推送 `changed {outbox}` 没带体时重问）；前端 `session-queue.ts::CHANNEL_OUTBOX` 按类型问，monitor 这一侧零发送点",
    ),
    (
        "outbox-listed",
        "typed：一份名单到了，交编号（`sent` · 队里那几条）给桌子认结局；前端 `session-queue.ts::CHANNEL_OUTBOX` 按类型问，monitor 这一侧零发送点",
    ),
    (
        "outbox-ack",
        "typed：结局认到第几号；前端 `session-queue.ts::CHANNEL_OUTBOX` 按类型问（`outbox.ts` 交完结局后），monitor 这一侧零发送点",
    ),
    (
        "outbox-adopt",
        "typed：旧版本地存储里的待发交给桌子收下（升级迁移那一路）；前端 `session-queue.ts::CHANNEL_OUTBOX` 按类型问，monitor 这一侧零发送点",
    ),
    (
        "session-queue-read",
        "typed：一条会话此刻的名单（推送 `changed {session_queue}` 没带体时重问）；前端 `session-queue.ts` 按类型问，monitor 这一侧零发送点",
    ),
    (
        "session-rewind-options",
        "typed：编辑已发的一句、发送那一下给哪几项（会话那台照那一家申报的交出）；前端 `session-queue.ts` 按类型问，monitor 这一侧零发送点",
    ),
    // 会话中途换模型 · 切权限档：那台送那一家的那一行 / 按切档键、从记录里读回，界面直接说。
    (
        "session-model",
        "typed：后端出成品 `ModelSwitched`（`faces/sessions/session_model_face.rs`：在等人不送、读回换成了什么）；前端 `src/frontend/ui/features/sessions/session-writes.ts::switchModel` 按类型问，monitor 这一侧零发送点",
    ),
    (
        "session-permission",
        "typed：后端出成品 `ModeSwitched`（`faces/sessions/session_mode_face.rs`：按那一家的循环键、读回到了为止）；前端 `src/frontend/ui/features/sessions/session-writes.ts::switchPermission` 按类型问，monitor 这一侧零发送点",
    ),
    // 中断这一轮：输入框在跑时的 ■，会话那台判能不能停、回送到没送到。
    (
        "session-interrupt",
        "typed：会话那台按那一家的中断键停这一轮、回结局（拒了带那台那一句）；前端 `src/frontend/ui/features/sessions/record/composer.ts` 的 ■ 按类型问，monitor 这一侧零发送点",
    ),
    // 钩子诊断：本机远端两条 Tauri 命令合成一条帧命令，界面直接问那台。
    (
        "hooks-diag",
        "后端出成品 `{supported, families}`（`control/bus/hooks.rs`，每家读那台自己的钩子文件 ＋ stat，声明了信任的再读信任那份，只读）；\
         前端 `src/frontend/ui/features/bus/cc-bus-hooks-reads.ts::fetchHooksReport` 问（扩展页 cc-bus 那一行每台一问），monitor 这一侧零发送点",
    ),
    // 〔⑬「monitor 零 SSH」〕公钥推送：本机后端读 `.pub` · 按名字找那台 · 一律问那台后端写（不在就没成），界面直接问本机。
    (
        "pubkey-push",
        "后端出成品 `{said}`（`control/machines/pubkey.rs`，金样 `pubkey-push.golden.json`）；前端 `src/frontend/ui/features/machines/pubkey-push.ts::pushPublicKey` 问、原样交出\
         （形状由握手指纹核过），monitor 这一侧零发送点",
    ),
    // 文件与数据：同一份足迹重排的成品（`src/backend/footprint/data.rs`）。
    (
        "data-report",
        "后端出成品 `{changedFiles, todo, tmux, counts, rank, own}`；前端 `src/frontend/ui/features/machines/footprint/settings/data-reads.ts::readDataReport` 问（typed，\
         形状由握手指纹核过）；monitor 这一侧零发送点，本机那一栏只答它自己那台那几行的事实（`footprint_client_facts`）",
    ),
    // 首次运行「开始用」那份数：本机后端判三步、剩几步；机器表台数由界面带上。
    (
        "first-run",
        "本机后端读启动文件与账号库清单判三步（`src/backend/footprint/readiness.rs`）；前端 `src/frontend/ui/features/machines/footprint/settings/readiness-reads.ts::readReadiness` 问\
         （设置窗机器页「开始用」· 主窗口状态栏那一枚），monitor 这一侧零发送点",
    ),
    // 离线那台的上次值：本机后端读写它自己的 `~/.cc-monitor/cache/last-seen.json`。
    (
        "last-seen-read",
        "本机后端读自己那份小文件（`src/backend/footprint/last_seen.rs`）；前端 `src/frontend/ui/features/machines/footprint/last-seen.ts::recallSeen` 问（那台问不到时画上次的），\
         monitor 这一侧零发送点",
    ),
    (
        "last-seen-write",
        "本机后端读—改—写自己那份小文件；前端 `src/frontend/ui/features/machines/footprint/last-seen.ts::rememberSeen` 交（账号清单 · 「文件与数据」读成了那一份），\
         monitor 这一侧零发送点",
    ),
    // 「待办」记下的一个选择：后端写它自己的 `~/.cc-monitor/chores.json`。
    (
        "chores-mark",
        "后端读—改—写自己那份小文件（`src/backend/footprint/chores/marks.rs`）；前端 `src/frontend/ui/features/machines/footprint/settings/data-reads.ts::markChore` 问\
         （「待办」里［不用了］［还是要做］· 别名页［我自己贴］［改由 cc-monitor 接上］），monitor 这一侧零发送点",
    ),
    // 几台的「文件与数据」与件数合成一份：本机后端自己问到各台的 `data-report`、逐格相加。
    (
        "chores-merge",
        "后端出成品（`src/backend/faces/machines/footprint/footprint_report_face.rs::chores_merge_with` → `src/backend/footprint/chores/mod.rs::merge_counts`）；\
         前端 `src/frontend/ui/features/machines/footprint/settings/data-reads.ts::readChores` 问本机后端（「文件与数据」· 设置窗角标 · 主窗口状态栏），monitor 这一侧零发送点",
    ),
    // 换 Claude 目录前那一问：后端 stat 两次、回写好的那一句。
    (
        "agent-home-check",
        "后端出成品 `{said}`（`src/backend/footprint/agent_home_check.rs`，能用 ⇒ `null`）；前端 `src/frontend/ui/settings/claude-dir-check.ts::claudeDirProblem` 问、照抄那一句；\
         monitor 这一侧零发送点（界面不再自己问两次 `files-stat` 去判）",
    ),
    // 「文件与数据」每行写了多少 · 每分钟：那台后端内存里的计量表。
    (
        "own-io",
        "新帧命令：后端出成品 `{rows}`（每行 `id · wrote · rate`）（`src/backend/footprint/own_io.rs`，两格写好的字）；前端 \
         `src/frontend/ui/features/machines/footprint/settings/data-reads.ts::readOwnIo` 问那台、按 `id` 照抄，monitor 这一侧零发送点",
    ),
    // 生在帧面上、界面直接问的一条（不是只读宿主那一族，故不进 `BORN_ON_FRAME`）。
    (
        "resync",
        "新帧命令（手动对齐）：后端出成品 `{added, removed, retagged, watchers}`（`resync_face.rs` → `observe/watcher.rs::resync`）；\
         前端 `src/frontend/ui/control-said.ts::resync` 问、按类型收（`callTyped`），monitor 这一侧零发送点",
    ),
    (
        "sessions-needs-merge",
        "`BORN_ON_FRAME` 那一条：本机后端问到各台的需手动整份、合成一份 ＋ 总数（`face_core::needs::merge_needs`，照各项的 `rank`；手机核心逐台问完调同一份）；\
         前端 `needs-book.ts` 问本机后端（入口 · 浮层 · `Ctrl+J` · 窗口标题走它），monitor 这一侧零发送点",
    ),
    (
        "machine-interrupts",
        "`BORN_ON_FRAME` 那一条：后端出成品 `{relayedSessions, relayedMaybe, liveStreams, forwards}`（`accounts/manage/library.rs::machine_product`）；\
         前端 `src/frontend/ui/features/sessions/asks/settings/interrupts.ts::askInterruptRows` 只问本机后端（它经那台常驻流问到、并好再答）、按生成类型收，monitor 这一侧零发送点",
    ),
    // 生在帧面上、界面直接问的那一条。
    (
        "backend-log",
        "`BORN_ON_FRAME` 那一条：后端出成品 `{path, size, text, truncated}`（`read_face.rs::log_tail`，读本进程被交的那份诊断文件）；\
         前端 `src/frontend/ui/features/machines/settings/backend-section.ts::readBackendLog` 按形状收，monitor 这一侧零发送点",
    ),
    // A 组第一批：后端已是成品、monitor 只在转的那一条。
    // 生在帧面上、界面直接问的第二条。
    (
        "history-facts",
        "`BORN_ON_FRAME` 那一条：后端出成品 `{end, forkedFrom, touchedFiles, agents, usage}`（`observe/recognize/facts.rs`），\
         续传令牌就是上一份成品原样；前端 `src/frontend/ui/features/sessions/session-reads.ts::readSessionFacts` 按类型问（`callTyped`），\
         monitor 这一侧零发送点（它替掉的是前端 `onLine` 上四个旁路记账员，不是一条 monitor 命令）",
    ),
    (
        "history-turns",
        "`BORN_ON_FRAME` 那一条：后端出成品 `{from, end, turns}`（`observe/recognize/turns.rs`，一轮的摘要，与大纲同源）；\
         前端 `src/frontend/ui/features/sessions/session-reads.ts::readTurns` 问、`decodeTurns` 按恰好的键集合收，monitor 这一侧零发送点",
    ),
    (
        "history-record",
        "`BORN_ON_FRAME`（U4b）那一条：后端应答就是成品 `{present, root}`，monitor 那条命令（`probe_session_record`）\
         只在转、核两格 —— 核验搬到唯一的消费者 `src/frontend/ui/features/sessions/session-reads.ts::decodeRecord`（缺一格仍是契约坏了，不读成「不在」），\
         命令与发送端（`frame_query::record`）删了",
    ),
    // A 组第二批：`app.backend-policy`（S5 进主线后前置满足）。
    (
        "exit-policy-read",
        "问那台机器「退出行为」那个值：monitor 那条命令（`backend_exit_policy`）只在拦空白名 ＋ 转 ＋ 原样交回，\
         解释本来就在界面（`settings/backend-section.ts::readExitAnswer`）⇒ 设置页经通道直接问，命令删了。\
         ⚠ monitor 自己**另有**一处问它（退出臂，见 [`ASKED_BY_MONITOR_ITSELF`]）—— 那不是替界面转",
    ),
    (
        "exit-policy-set",
        "交那台机器写那个值：同上一行（`set_backend_exit_policy` 删了），画的仍是后端写完读回来的那一份",
    ),
    (
        "accounts-add",
        "账号库那一族：生来就走通道（从没过 monitor）—— 那台后端做完回成品，界面 `account-ops.ts` 按生成的线上类型收",
    ),
    (
        "accounts-init",
        "账号库那一族：生来就走通道（从没过 monitor）—— 那台后端做完回成品，界面 `account-ops.ts` 按生成的线上类型收",
    ),
    (
        "accounts-login-cmd",
        "账号库那一族：生来就走通道（从没过 monitor）—— 那台后端做完回成品，界面 `account-ops.ts` 按生成的线上类型收",
    ),
    (
        "accounts-mcp-pick",
        "账号库那一族：各账号共用的 MCP，生来就走通道 —— 那台后端同步完回成品，界面 `account-ops.ts` 按生成的线上类型收",
    ),
    (
        "accounts-mcp-sync",
        "账号库那一族：各账号共用的 MCP，生来就走通道 —— 那台后端同步完回成品，界面 `account-ops.ts` 按生成的线上类型收",
    ),
    (
        "accounts-mcp-read",
        "账号库那一族：各账号共用的 MCP，生来就走通道 —— 那台后端同步完回成品，界面 `account-ops.ts` 按生成的线上类型收",
    ),
    (
        "accounts-mcp-remove",
        "账号库那一族：各账号共用的 MCP，生来就走通道 —— 那台后端同步完回成品，界面 `account-ops.ts` 按生成的线上类型收",
    ),
    (
        "accounts-remove",
        "账号库那一族：生来就走通道（从没过 monitor）—— 那台后端做完回成品，界面 `account-ops.ts` 按生成的线上类型收",
    ),
    (
        "accounts-repair",
        "账号库那一族：生来就走通道（从没过 monitor）—— 那台后端做完回成品，界面 `account-ops.ts` 按生成的线上类型收",
    ),
    (
        "accounts-rollback",
        "账号库那一族：生来就走通道（从没过 monitor）—— 那台后端做完回成品，界面 `account-ops.ts` 按生成的线上类型收",
    ),
    (
        "accounts-set-default",
        "设这台的默认号（起会话跟随时没有上次的号就落它）：设置账号页 · 状态栏账号选单 · 命令面板三处都经 `account-ops.ts::accountsSetDefault`；monitor 那份默认号删了",
    ),
    (
        "accounts-verify",
        "账号库那一族：生来就走通道（从没过 monitor）—— 那台后端做完回成品，界面 `account-ops.ts` 按生成的线上类型收",
    ),
    // 注解两条（「上次用哪个号起」那一条并进 `session-account`）：读写者换成本机常驻后端（`history_annotations.rs`，文件原地不动）；monitor 那两条命令
    //   （`update_history_metadata` 与列上次账号那一条）与删会话时那一句清注解删了，界面经 `src/frontend/ui/features/sessions/history/history-reads.ts` 问 `<local>`。
    (
        "history-annotate",
        "改一条注解：后端严格读 → 只改那一条 → 原子写，回那一条（`history-reads.ts::annotate` 按类型收）",
    ),
    // 组（`history/groups.rs`）：生来就走通道。读只问本机（它问到各台并成一份），建 · 改名 · 解散问家那台；进出组 · 固定走上面那条注解。
    (
        "groups-read",
        "本机后端问到各台的组那一半、并成一份（名字 · 组员 · 组头那一句 · 哪台上次所知）；界面 `group-book.ts` 按类型收、照画",
    ),
    (
        "groups-write",
        "建 · 改名 · 解散家在那台的组：后端经 `Own` 写那台的注解文件 `groups` 那一节（`group-book.ts` 交、回那一组）",
    ),
    (
        "history-branch",
        "主线外清单冷读：查看器与子运行窗口打开时问一次（`record-reads.ts::decodeBranch` 按形状收），之后跟实时帧 `branch`",
    ),
    // `creds.apikey` 写：界面经 `src/frontend/ui/features/accounts/apikey-reads.ts::writeApikeyKey` 直接交那台后端（账号 id 由后端推）。
    (
        "apikey-key-set",
        "给一个号配 key：推 id 住后端写口（`acct_core` 那一份规则），核路径由常驻后端的身份（hello 的 `host_env`）答",
    ),
    // skill 卸的「看」那一半：生来就走通道（没有过 monitor 那一条）。
    // A 组 `tmux.manage` 第一格：抓一屏（今天走终端管理那一条）。
    (
        "terminal-preview",
        "后端应答就是成品（逐行文本 ＋ 尺寸光标），按名单里的句柄 / 会话 ID 指；拒绝码说成人话那一份住唯一的消费者那一侧\
         `src/frontend/ui/features/sessions/terminals/terminal-reads.ts`（终端页 `terminal-page.ts` 调它）",
    ),
    (
        "terminals-end",
        "结束一批终端跨几台（两种宿主同一条，身份门 ＋ 窗口门在各台先过、对句柄下手）：本机后端 `faces/sessions/terminals/terminals_end_face.rs` 按台分组、合好那一句；\
         界面 `src/frontend/ui/features/sessions/terminals/terminal-reads.ts::endTerminals` 交一条、`end-confirm.ts::sayReply` 照摆",
    ),
    (
        "terminal-take-input",
        "托管终端接管输入：后端回那一行此刻的输入那一格（`terminal-reads.ts::takeInput`），终端页就地换上",
    ),
    (
        "terminal-release-input",
        "托管终端交还输入：同上（`terminal-reads.ts::releaseInput`）",
    ),
    (
        "bus-list",
        "查一个 agent 在不在线：后端应答就是成品（名单 ＋ 每人 `live`），monitor 那条命令只在转 ＋ 按 id 挑一个 ——\
         挑人与「问不到 ≠ 离线」搬到 `src/frontend/ui/features/bus/cc-bus-control.ts::agentOnline`",
    ),
    // `session.tasks`。
    (
        "tasks-list",
        "后端出成品 `{tasks}`（字段怎么读住适配层 `agents/claudecode/tasks.rs`，成品句住 `tasks_query.rs`），界面 `tasks-panel.ts::decodeTasks` 按形状收；\
         monitor 那条命令（`get_session_tasks`）与行解释（`parse_task_lines`）删了。\
推送那一路也不经 monitor 问了：后端 `changed {tasks}` 帧 ⇒ 通道 `changed/tasks`，界面收到自己重问",
    ),
    // 驾驶舱读收件箱：后端转调 cc-bus 新加的机器可读读命令、出成品，界面 `cc-bus-control.ts` 按形状收；
    //   monitor 那两条 Tauri 命令与整套 shell 读（本机 `bash -lc` ＋ 远端拨号链路）删了。
    (
        "bus-inbox",
        "新帧命令：后端转调只读的 `cc-bus log`（不推已读位置）、出成品 `{messages, skipped, truncated}`，\
         界面 `cc-bus-control.ts::decodeInbox` 按形状收",
    ),
    // `mcp-sync-source` / `-preview` / `-apply` 三条界面不再直问（那是经前端中继）：
    //   界面只问本机那两条枢纽命令，枢纽向来源那台取、向被写那台写（内层三条只经枢纽）。
    (
        "assets-sync",
        "界面直问本机常驻后端（远端那一页只报 `origin`，够到那台用握手时 `remote-reach` 登记的那一行）；成品 `{self, synced, reach}`，\
         `assets-sync-reads.ts::syncAssets` 问（typed，形状由握手指纹核过）",
    ),
    (
        "aliases-block-install",
        "新帧命令：别名那一族（规则 · 方言 · 围栏住那台后端 `control/sessions/launch/aliases/`），monitor 那六条 Tauri 命令删了",
    ),
    (
        "aliases-block-remove",
        "新帧命令：别名那一族（规则 · 方言 · 围栏住那台后端 `control/sessions/launch/aliases/`），monitor 那六条 Tauri 命令删了",
    ),
    (
        "aliases-block-render",
        "新帧命令：别名那一族（规则 · 方言 · 围栏住那台后端 `control/sessions/launch/aliases/`），monitor 那六条 Tauri 命令删了",
    ),
    (
        "profiles-read",
        "新帧命令：设置窗「别名与配置文件」那一页（配置文件按「基于」排成树，合并只在那台后端 `control/sessions/launch/aliases/page.rs`）；前端 `src/frontend/ui/features/sessions/launch/profiles-reads.ts` 问",
    ),
    (
        "profiles-resolve",
        "新帧命令：设置窗「别名与配置文件」那一页（配置文件按「基于」排成树，合并只在那台后端 `control/sessions/launch/aliases/page.rs`）；前端 `src/frontend/ui/features/sessions/launch/profiles-reads.ts` 问",
    ),
    (
        "profiles-impact",
        "新帧命令：设置窗「别名与配置文件」那一页（配置文件按「基于」排成树，合并只在那台后端 `control/sessions/launch/aliases/page.rs`）；前端 `src/frontend/ui/features/sessions/launch/profiles-reads.ts` 问",
    ),
    (
        "profiles-bases",
        "新帧命令：设置窗「别名与配置文件」那一页（配置文件按「基于」排成树，合并只在那台后端 `control/sessions/launch/aliases/page.rs`）；前端 `src/frontend/ui/features/sessions/launch/profiles-reads.ts` 问",
    ),
    (
        "profiles-write",
        "新帧命令：设置窗「别名与配置文件」那一页（配置文件按「基于」排成树，合并只在那台后端 `control/sessions/launch/aliases/page.rs`）；前端 `src/frontend/ui/features/sessions/launch/profiles-reads.ts` 问",
    ),
    (
        "aliases-read",
        "新帧命令：别名那一族（规则 · 方言 · 围栏住那台后端 `control/sessions/launch/aliases/`），monitor 那六条 Tauri 命令删了",
    ),
    (
        "powershell-policy-set",
        "新帧命令：那一代 PowerShell 的执行策略设成当前用户 `RemoteSigned`（`control/sessions/launch/aliases/mod.rs::answer_policy_set`）；\
         前端 `src/frontend/ui/features/sessions/launch/alias-reads.ts::allowLocalScripts` 问（用户点了、确认了之后），monitor 这一侧零发送点",
    ),
    (
        "needs-answer",
        "新帧命令：答一条挂着的待答请求（`control/sessions/asks/`：第一个答案落下、其余回别处已答 gone）；\
         前端 `src/frontend/ui/features/sessions/asks/answer-reads.ts::answerNeeds` 问（答题块里点了那一项），monitor 这一侧零发送点",
    ),
    (
        "prose-hl",
        "新帧命令：拉一段正文的代码高亮（`faces/sessions/record/prose_hl_face.rs`，md-core 的高亮器常驻一份、按内容缓存）；\
         前端 `src/frontend/ui/features/sessions/record/cards/index.ts::hlFrom` 建一段正文时问，monitor 这一侧零发送点",
    ),
    (
        "md-doc",
        "新帧命令：一段 Markdown 原文由后端解析成块树（`faces/sessions/record/md_doc_face.rs`，md-core 解析）；\
         前端 `src/frontend/ui/features/sessions/record/render.ts` 思考展开 · 工具结果 MD 模式 · 计划格正文时问，monitor 这一侧零发送点",
    ),
    // `skill-read` / `skill-install-plan` / `skill-install-apply` 界面不再直问：只经本机那两条枢纽命令。
    // `files-ls` 那一行退役：数据位置页 `$PROFILE` 备份那一格随它的读口一起删了（文件窗口自己列目录不经界面）。
    // `files-stat` 那一行退役：Claude 目录像不像改由后端 `agent-home-check` 一条命令判（见上），界面不再自己问。
    // 远端屏幕那一格（界面一格）：屏名单与截图都由那台后端答，判谁持有 · 有没有主人在后端。
    ("screen-list", "新帧命令：问一台的屏名单（按台分组在界面，判谁持有在后端）；界面只排版"),
    ("screen-shot", "新帧命令：截一张、可交给开屏那条会话（有没有主人后端判）；界面只排版"),
    // 翻译插件那一格：开关 · 要译文 · 目标语言都由会话所在那台后端答，段尾那一句与语言标签也是它写好的。
    ("translate-want", "新帧命令：屏上这几段此刻的样子（存着的直接回、没译过的排进批）；界面照格摆"),
    ("translate-set", "新帧命令：这条会话开 · 关「译」；界面只画那一颗"),
    ("translate-lang-read", "新帧命令：那台的目标语言与可选的几种（标签后端写好）；界面只排版"),
    ("translate-lang-set", "新帧命令：改那台的目标语言；界面只排版"),
];

/// monitor 生产段里**拼写与某条已迁帧命令相同、却不是发送点**的字面量 —— `(拼写, 处数, 为什么)`。
///
/// 下面那条判据按字面量 `"<op>"` 数 monitor 里还剩几个发送点；`kill` 这个词在 monitor 里另有一处正当的用法
/// （起系统的 `kill` 进程），它与帧命令 `kill` 同拼写、不同义。两向相等：多一处 = 又长出一个发送点（或又一处同拼写，
/// 要来这里表态）；少一处 = 那一处用法没了，这一行馊了。
// 原先唯一一行（`kill`：`local_backend_host.rs` 起系统的 `kill` 进程发 SIGTERM）随那条路一起删了 ——
//   本机「停」改走一次性 `--resident-stop`，monitor 生产段里 `kill` 这个拼写一处都不剩 ⇒ 表空着（两向相等照旧成立）。
const SAME_SPELLING_NOT_A_SEND: &[(&str, usize, &str)] = &[
    (
        "resync",
        1,
        "`inbound_client::RESYNC_OP`：认出 `resync` 的应答、把它交回的那台当下能力事实换进 `Offer` —— 不发任何东西",
    ),
];

/// **monitor 自己**（不是替界面转）也要问的帧命令 —— `(帧命令, 生产段里几处, 为什么)`。
///
/// 它们同时在 [`CHANNELED_ELSEWHERE`] 里（界面那一问已走通道）；下面那条判据里 monitor 生产段的字面量
/// 从此 == 本表登记的处数（两向相等：多一处 = 又长出一个替界面转的发送点；
/// 少一处 = monitor 那件自己的事不问了，这一行馊了）。
const ASKED_BY_MONITOR_ITSELF: &[(&str, usize, &str)] = &[
    (
        "exit-policy-read",
        1,
        "退出臂在决定那一刻现问一次（`backend_policy::kill_on_exit_now`）：\
         monitor 自己要不要跟着收那台后端 —— 它的答案不给界面",
    ),
    (
        "machine-interrupts",
        1,
        "关主窗那一下壳自己问（`main_close.rs::ask_hub`）：不经网页 JS，网页卡住也关得掉",
    ),
    (
        "machine-read",
        2,
        "文件窗口（`filewin/source.rs::machine_now`）：那台通不通先问一次此刻的成品，之后照 `changed/machine` 换（窗口自己的断线条）；\
         开窗那一刻（`filewin/entry.rs::machine_names`）问一次「复制到另一台」那一列有哪几台",
    ),
    // `skill-uninstall-plan` 那一行退役：卸那一趟的删与摘记录进了被卸那台后端（`skill-uninstall-apply`），monitor 零处问它。
    // `tasks-list` 那一行退役：本机任务 notify 删了（监视进后端，`changed {tasks}` 帧 ⇒ 通道 `changed/tasks`），
    //   monitor 零处再问它。
    // `files-ls` · `files-stat` 不在这里：界面不再问它们（见上表），文件窗口列目录 · 看属性
    //   （`cmd_wire::files::LsReq` · `cmd_wire::files::StatReq` …）是另一个前端自己的事。
    // 文件窗口「在此打开终端」。窗口只交意图（经通道 `terminal-open`），
    //   monitor 接下来补机器事实、问本机后端渲那一行、开窗（`chan/host.rs::terminal_open`，照类型问 `TerminalSshReq`）—— 与主界面开终端同一条路。
    (
        "terminal-ssh",
        1,
        "文件窗口「在此打开终端」（`chan/host.rs::terminal_open`）：monitor 接下窗口交来的意图，问本机后端渲 ssh 那一行",
    ),
];

/// **只由 monitor 发、界面不发**的帧命令 —— `(帧命令, 生产段里几处, 为什么)`。两向相等：monitor 生产段的字面量 == 登记的处数，
/// 界面 `chan.call` 的操作名里没有它（界面又长出一处发送点 = 两条路并存）。
const SENT_BY_MONITOR_ONLY: &[(&str, usize, &str)] = &[
    (
        "terminal-unfollow",
        1,
        "〔退订挂在订阅上〕界面那条 `terminal-screen/<票>` 撤掉（撤单 · 被重订 · 页面重载 · 窗口没了）时，\
         会话流句柄替界面向那台退订（`event_replay.rs::unfollow`）；重载时界面没人能发，所以只住壳这一处",
    ),
];

/// 后端 `stream/inbound/` 生产段里登记的全部帧命令名（异源：从后端源码数，不读本文件的表）。
fn backend_registered_commands() -> std::collections::BTreeSet<String> {
    backend_command_blocks()
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

/// 前端与 monitor 都不再发、改由本机后端问各台的那几条（跨台合并去信差之后）—— `(帧命令, 谁在问)`。
/// 前端那一侧的通道操作名里没有它们（[`the_channeled_ops_are_sent_only_through_the_channel`] 两向管）。
const ASKED_BY_BACKEND: &[(&str, &str)] = &[(
    "history-search",
    "本机后端 `history-search-merge` 经 `--resident-call` 问各台的常驻（`src/backend/faces/sessions/history/search_face.rs::merge_with`）；\
     手机逐台直连问、交它的 Rust 核心合",
)];

/// 还留在 monitor 侧发送的那几条 —— `(帧命令, 为什么今天不迁)`。**不是豁免清单**：
/// 下面那条判据要求它们**真的**还有 monitor 侧发送点（没了 ⇒ 这一行的理由已经馊了）。
///
/// 判准是「业务解释只有一个家」，正路是「解释挪进后端、直接出成品」；下面每行写清卡在哪。
const HELD_BACK: &[(&str, &str)] = &[
    // `accounts-list` 那一行挪进了 [`CHANNELED`]（账号域搬家做了：后端出成品、并它自己那份表）。
    // 下面三行：`history-read` / `history-subagents` **等后端二次拆包**，
    //   `history-tail` 归 CF2（`subscribe`）。三行都仍有 monitor 侧发送点（判据照旧要求它们真有）。
    // `history-subagents` 那一行摘了（命令换成出成品的 `history-subagent`，进了 [`CHANNELED`]）。
    (
        "history-read",
        "**monitor 旁路快照的流机器在用**（`history-tail` 第一页之后的分页，`stream_source::fetch_snapshot`）：应答已是后端出的逐行成品\
         （`{rows: [{end, hash, message?, cwd?}]}`，记录解释住后端 `agents/claudecode/`），monitor 只编号、攒批、转交 —— \
         它是会话流那一路的输入，不是前端查询（同 `history-tail`）",
    ),
    (
        "history-tail",
        "**归 CF2（`subscribe`）**：它不是前端查询，只被实时 tab 的快照续点用（`stream_source` 的流机器）——\
         会话流收口成 `subscribe`时由 CF2 处置，不属于 `call`",
    ),
    // 〔C4a 与 SR1a 合并〕SR1a 同波搬上来的 `history-index` / `history-user-inputs` / `history-find` 三行
    // 挪进了 [`CHANNELED`]（后端出成品）。
];

/// monitor 生产段（`src/frontend/shell/src/**/*.rs`，剥注释与 `#[cfg(test)]`）里，一条帧命令被点名几次：
/// 它的字面量，加上照类型问时造它入参的那几处（`cmd_wire::Call` 那张表里名字是它的入参类型 `<类型> {` 那一形），
/// 再加上从类型取命令名交给共用零件去发的那几处（`<类型 as cmd_wire::Call>::NAME` 那一形）。
fn monitor_literal_count(op: &str) -> usize {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let needle = format!("\"{op}\"");
    let built: Vec<String> = guard_core::call_reqs_named(op)
        .into_iter()
        .flat_map(|r| [format!("{r} {{"), format!("{r} as cmd_wire::Call>::NAME")])
        .collect();
    guard_core::scan_tree!(&dir, &["rs"])
        .into_iter()
        .map(|(_, src)| {
            let prod = guard_core::production_code(&src);
            prod.matches(needle.as_str()).count()
                + built
                    .iter()
                    .map(|b| {
                        // 定义 · 函数的返回类型后面也跟着 `{`，不是造一份入参。
                        guard_core::word_count(&prod, b)
                            - prod.matches(format!("struct {b}").as_str()).count()
                            - prod.matches(format!("-> {b}").as_str()).count()
                    })
                    .sum::<usize>()
        })
        .sum()
}

/// 前端生产 TS（`src/**/*.ts`，剥注释；测试文件整棵住 `tests/`，不在这棵树里）里 `chan.call(` 调用点的操作名 ——
/// **必须是字面量**。
/// 回 `(操作名集合, 不是字面量的那几处)`。
fn frontend_chan_ops() -> (std::collections::BTreeSet<String>, Vec<String>) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut ops = std::collections::BTreeSet::new();
    let mut not_literal = Vec::new();
    for (p, src) in guard_core::scan_tree!(&root.join("src"), &["ts"]) {
        let rel = p.to_string_lossy().replace('\\', "/");
        chan_ops_in(
            &guard_core::strip_comment_lines(&src),
            &rel,
            &mut ops,
            &mut not_literal,
        );
    }
    (ops, not_literal)
}

/// typed 帧命令的那一口（`ipc/chan-caller.ts::callTyped`）：调用点的操作名同样必须是字面量；
/// 它自己里面那一处 `chan.call(origin, cmd, …)` 是唯一一处不是字面量的（操作名从它的调用点来）。
const TYPED_CALL: &str = "callTyped(";
const TYPED_CALL_HOME: (&str, &str) = ("src/frontend/ui/ipc/chan-caller.ts", "cmd,");

/// 一段（已剥注释的）TS 里 `chan.call(` 与 `callTyped(` 的操作名。前面紧挨标识符字符的不算（`mychan.call(`）。
fn chan_ops_in(
    code: &str,
    rel: &str,
    ops: &mut std::collections::BTreeSet<String>,
    not_literal: &mut Vec<String>,
) {
    let sites = code
        .match_indices("chan.call(")
        .map(|(at, _)| (at, "chan.call("))
        .chain(
            code.match_indices(TYPED_CALL)
                .map(|(at, _)| (at, TYPED_CALL)),
        );
    for (at, entry) in sites {
        if code[..at]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '$')
        {
            continue;
        }
        let args = &code[at + entry.len()..];
        // 第二个实参：跳过第一个逗号之前的 origin。
        let Some(comma) = args.find(',') else {
            not_literal.push(format!("{rel}: 实参表不完整"));
            continue;
        };
        let second = args[comma + 1..].trim_start();
        if entry == "chan.call("
            && rel.ends_with(TYPED_CALL_HOME.0)
            && second.starts_with(TYPED_CALL_HOME.1)
        {
            continue;
        }
        match second.strip_prefix('"').and_then(|r| r.split_once('"')) {
            Some((op, _)) => {
                ops.insert(op.to_string());
            }
            None => not_literal.push(format!(
                "{rel}: {}",
                second.chars().take(40).collect::<String>()
            )),
        }
    }
}

/// ★★ 帧面只读查询的分区：[`MOVED`] 右列 == [`CHANNELED`] ⊔ [`HELD_BACK`] ⊔ [`ASKED_BY_BACKEND`]（不相交、每行都写了理由）。
/// （C4a 立它时是 C1 那八条；SR1a 同波又搬上来三条 ⇒ 今天十一条。）
#[test]
fn the_eight_are_partitioned_into_channeled_and_held_back() {
    let moved = sorted(MOVED.iter().map(|(_, c)| c.to_string()));
    let mut both: Vec<String> = CHANNELED
        .iter()
        .chain(HELD_BACK)
        .chain(ASKED_BY_BACKEND)
        .map(|(c, _)| c.to_string())
        .collect();
    let n = both.len();
    both.sort();
    both.dedup();
    assert_eq!(
        both.len(),
        n,
        "同一条帧命令同时在「已迁」与「未迁」两张表里"
    );
    assert_eq!(
        both, moved,
        "已迁 ⊔ 未迁 ⊔ 后端在问 != C1 的八条（`MOVED` 右列）"
    );
    for (c, why) in CHANNELED.iter().chain(HELD_BACK).chain(ASKED_BY_BACKEND) {
        assert!(!why.trim().is_empty(), "`{c}` 没写理由");
    }
}

/// ★★ **迁过去的只走通道（两向）**：
/// - 前端 `chan.call(` 的操作名集合 == [`CHANNELED`]（多一条 = 没登记就迁了；少一条 = 登记了却没迁）；
/// - monitor 生产段里 [`CHANNELED`] 每条零字面量（= 没有 monitor 侧发送点）；
/// - [`HELD_BACK`] 每条**还有** monitor 侧发送点 —— 没了就是理由馊了。
///
/// 两侧异源：一侧读 TS 语料，一侧读 Rust 生产段。
#[test]
fn the_channeled_ops_are_sent_only_through_the_channel() {
    let (ops, not_literal) = frontend_chan_ops();
    assert!(
        not_literal.is_empty(),
        "这几处 `chan.call(` 的操作名不是字面量 —— 本判据认不出它们说的是哪条：{not_literal:?}"
    );
    assert_eq!(
        ops.iter().cloned().collect::<Vec<_>>(),
        sorted(
            CHANNELED
                .iter()
                .chain(CHANNELED_ELSEWHERE)
                .map(|(c, _)| c.to_string())
        ),
        "前端经通道说的操作名 != 登记的「已迁」（`CHANNELED` ⊔ `CHANNELED_ELSEWHERE`）"
    );
    // 那一族之外的已迁：真是后端的帧命令（异源）· 不在 `MOVED` 里 · monitor 生产段零字面量。
    let registered = backend_registered_commands();
    assert!(
        registered.len() > 20,
        "从后端命令表只数到 {} 条帧命令 —— 抽取坏了",
        registered.len()
    );
    for (op, n, why) in SAME_SPELLING_NOT_A_SEND {
        assert!(!why.trim().is_empty(), "`{op}` 没写理由");
        assert!(*n > 0, "`{op}` 登记了 0 处同拼写 —— 那就不该在这张表里");
        assert!(
            CHANNELED_ELSEWHERE.iter().any(|(c, _)| c == op),
            "`{op}` 登记成「同拼写、不是发送点」，却不是已迁到通道的帧命令"
        );
    }
    for (op, _, why) in ASKED_BY_MONITOR_ITSELF {
        assert!(!why.trim().is_empty(), "`{op}` 没写理由");
        assert!(
            CHANNELED_ELSEWHERE.iter().any(|(c, _)| c == op),
            "`{op}` 登记成「monitor 自己也问」，却不在 `CHANNELED_ELSEWHERE` 里"
        );
    }
    for (op, why) in CHANNELED_ELSEWHERE {
        assert!(!why.trim().is_empty(), "`{op}` 没写理由");
        assert!(registered.contains(*op), "`{op}` 不是后端登记的帧命令");
        assert!(
            !MOVED.iter().any(|(_, c)| c == op),
            "`{op}` 是 `C1` 那一族的，该登记在 `CHANNELED`"
        );
        // monitor 自己也问的那几条另有登记的处数（`ASKED_BY_MONITOR_ITSELF`）。
        let itself: usize = ASKED_BY_MONITOR_ITSELF
            .iter()
            .filter(|(c, _, _)| c == op)
            .map(|(_, n, _)| *n)
            .sum();
        let homonyms: usize = SAME_SPELLING_NOT_A_SEND
            .iter()
            .filter(|(c, _, _)| c == op)
            .map(|(_, n, _)| *n)
            .sum();
        assert_eq!(
            monitor_literal_count(op),
            itself + homonyms,
            "`{op}` 已迁到通道，monitor 生产段却还有它的字面量（又长出了一个发送点）"
        );
    }
    for (op, n, why) in SENT_BY_MONITOR_ONLY {
        assert!(!why.trim().is_empty(), "`{op}` 没写理由");
        assert!(registered.contains(*op), "`{op}` 不是后端登记的帧命令");
        assert!(
            !ops.contains(*op),
            "`{op}` 登记成「只由 monitor 发」，界面却也经通道发它（两条路并存）"
        );
        assert!(
            !CHANNELED
                .iter()
                .chain(CHANNELED_ELSEWHERE)
                .any(|(c, _)| c == op),
            "`{op}` 同时登记在「界面经通道发」的表里"
        );
        assert_eq!(
            monitor_literal_count(op),
            *n,
            "`{op}` 在 monitor 生产段里的发送点处数 != 登记的 {n}"
        );
    }
    let mut still_sent_by_monitor: Vec<String> = Vec::new();
    for (op, _) in MOVED.iter().map(|(_, c)| (*c, ())) {
        if monitor_literal_count(op) > 0 {
            still_sent_by_monitor.push(op.to_string());
        }
    }
    still_sent_by_monitor.sort();
    still_sent_by_monitor.dedup();
    assert_eq!(
        still_sent_by_monitor,
        sorted(HELD_BACK.iter().map(|(c, _)| c.to_string())),
        "monitor 侧还在发的帧命令 != 登记的「未迁」。\n\
         多出来的：已迁的那条在 monitor 里又长出了发送点（两条路并存）；\n\
         少了的：未迁那一行的理由已经馊了（它其实没人发了）"
    );
    // 反空真 ①：monitor 那一侧的数法认得出一条真有发送点的（快照续点那一处）。
    assert!(
        monitor_literal_count("history-tail") > 0,
        "正控：`history-tail` 必有 monitor 侧发送点 —— 数法坏了"
    );
    // 反空真 ②：前端那一侧的识别器认得出字面量、认得出非字面量、不把 `mychan.call(` 当成它。
    let mut ops = std::collections::BTreeSet::new();
    let mut bad = Vec::new();
    chan_ops_in(
        "await chan.call(o, \"x-op\", p, Budget.within(1));\n\
         await chan.call(o, OP, p, budget);\n\
         mychan.call(o, \"nope\", p, b);\n",
        "probe.ts",
        &mut ops,
        &mut bad,
    );
    assert_eq!(
        ops.into_iter().collect::<Vec<_>>(),
        vec!["x-op".to_string()]
    );
    assert_eq!(bad.len(), 1, "非字面量那一处没被认出来：{bad:?}");
}

// ═════════════════════════════════════════════════════════════════════════════
// 本机查询接的是**正在跑的那份**常驻后端（WIN1 撤回的 F2 由这里接住）
// ═════════════════════════════════════════════════════════════════════════════
//
// 要求：「本机那几问从『exec 一次性本机后端』改走 `<local>` 长连接」·
// 「后端是给定的、不留退路」。RT1 F2 读数：旧那条 `run_query` 只认 exe 旁边那一份文件、
// 不认自释放之后正在跑的那一份 ⇒ Windows 上本机那几问一直「后端不在」。
// 三格，异源各在一处：
// ① 发送：本机那几问只经 `inbound_client::local_client()`；
// ② 谁能登记在 `<local>` 上：生产段里 `register(…)` 的文件集合 == 两个载体（常驻回环 · stdio 监护），
//    两处都是拿**已经回了 hello 的那条活连接**造客户端 ⇒ 登记在那里的就是正在跑的那一份；
// ③ 谁还在「找 exe 旁那份文件」：生产段里 `resolve_beside_this_exe(` 的调用点零处（查询不用它，起后端也不用它）。
// ④给终端窗口的 `CCM_BACKEND_BIN` 同病：两处都交 `local_backend_host::running_backend_bin()`。

/// 生产段里含 `needle` 的「文件::外层函数」集合（按行往回找最近的 `fn `）。
fn loc1a_sites(needle: &str) -> std::collections::BTreeSet<String> {
    let root = guard_core::addr::shell_src_root();
    let mut out = std::collections::BTreeSet::new();
    for (path, src) in guard_core::scan_tree!(&root, &["rs"]) {
        let prod = guard_core::production_code(&src);
        let lines: Vec<&str> = prod.lines().collect();
        let rel = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        for (i, l) in lines.iter().enumerate() {
            if !l.contains(needle) || l.trim_start().starts_with("pub fn ") {
                continue;
            }
            let f = lines[..=i]
                .iter()
                .rev()
                .find_map(|x| {
                    x.split(" fn ")
                        .nth(1)
                        .or_else(|| x.strip_prefix("fn "))
                        .map(|r| {
                            r.chars()
                                .take_while(|c| c.is_alphanumeric() || *c == '_')
                                .collect::<String>()
                        })
                        .filter(|n| !n.is_empty())
                })
                .unwrap_or_default();
            out.insert(format!("{rel}::{f}"));
        }
    }
    out
}

#[test]
fn local_queries_reach_the_running_resident_backend_not_a_file_beside_the_exe() {
    // ② 谁能登记本机那一格（登记表只有这一格：每一处 `register(` 都是）。
    let with_local: std::collections::BTreeSet<String> = loc1a_sites("inbound_client::register(")
        .into_iter()
        .collect();
    let want: std::collections::BTreeSet<String> = [
        "local_backend.rs::local_stdio_consumer",
        "local_backend_host.rs::attach_stream",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let files = |s: &std::collections::BTreeSet<String>| -> std::collections::BTreeSet<String> {
        s.iter()
            .map(|x| x.split("::").next().unwrap().to_string())
            .collect()
    };
    assert_eq!(
        files(&with_local),
        files(&want),
        "能登记在 `<local>` 上的生产文件变了 —— 只许是两个载体（拿活连接的 hello 造客户端的那两处）"
    );
    // ③ 谁还在找 exe 旁那份文件：一处都没有（size2 10-11：安装包旁边不再放后端，起它也只用内嵌那份）。
    let beside = loc1a_sites("resolve_beside_this_exe(");
    assert!(
        beside.is_empty(),
        "又有代码去找 exe 旁那份后端了：{beside:?} —— 本机查询只许问登记在 `<local>` 上的那条活连接（RT1 F2 那一形），起它只用内嵌那份"
    );
    // ④ 给终端窗口导 `CCM_BACKEND_BIN` 的那一格（WIN1 报备的同病）：两处调用都交**正在跑的那一份**。
    //    两向：`backend_bin_env_for_window(` 的生产调用点 == 实参是 `running_backend_bin()` 的那几处。
    // 开窗的两个平台臂（两处调用都在里面）搬进 `platform/terminal.rs`。
    let launch = guard_core::production_code(include_str!(
        "../../../src/frontend/shell/src/platform/terminal.rs"
    ));
    let calls = launch.matches("backend_bin_env_for_window(").count();
    let running = launch
        .matches("backend_bin_env_for_window(\n        crate::local_backend_host::running_backend_bin(),")
        .count();
    assert!(
        calls >= 1,
        "尺子瞎了：platform/terminal.rs 里一处 `backend_bin_env_for_window(` 都没数到"
    );
    assert_eq!(
        calls, running,
        "给终端窗口的后端路径有一处不是「正在跑的那一份」（`running_backend_bin`）"
    );
    // 正控：同一把尺子数得到一处明摆着的调用。
    assert!(loc1a_sites("fn backend_bin_env_for_window(").len() == 1);
}

// ════════════════════════════════════════════════════════════════════════════
// 一件事一个总期限（分页读逐页收紧，不重新计时）
//
//  守的要求：「**一次调用一个绝对时刻**，不是每跳一个 `Duration`」·
//  「`Duration` 跨跳传递时每一跳都会重新开始计时 —— 那正是病 2 的机制。绝对时刻只能收紧、不能放宽」·
//  「**造**期限的那一手住调用方」。
// ════════════════════════════════════════════════════════════════════════════

use crate::inbound_client::{park, InboundClient};
use tokio::io::AsyncBufReadExt;

/// 一个真 `InboundClient` 接一根内存双工管子，登记在 `<local>` 名下（本机后端那条通道；调用方先拿 `local_origin_test_lock`）；
/// 对端（本机后端）由用例扮演：从管子里读请求行、经 `route_reply` 把应答交回（同生产里读循环做的那一步）。
/// 问别的台也走这一条：信封多一格 `machine`，本机后端转给它那条常驻流（A10-3-2-3）。
fn local_channel_for_test(
    commands: &[&str],
) -> (
    std::sync::Arc<InboundClient>,
    tokio::io::BufReader<tokio::io::DuplexStream>,
) {
    let (mine, theirs) = tokio::io::duplex(64 * 1024);
    let hello = crate::inbound_client::witness_of(&crate::frame_fixtures::our_hello(commands))
        .expect("是 Hello 帧");
    let client = park(mine).into_client(hello);
    inbound_client::register(client.clone());
    (client, tokio::io::BufReader::new(theirs))
}

/// 读对端收到的下一行请求；`within` 内没有 ⇒ `None`。
async fn next_request(
    peer: &mut tokio::io::BufReader<tokio::io::DuplexStream>,
    within: Duration,
) -> Option<Value> {
    let mut line = String::new();
    match tokio::time::timeout(within, peer.read_line(&mut line)).await {
        Ok(Ok(n)) if n > 0 => Some(serde_json::from_str(line.trim_end()).expect("请求行是 JSON")),
        _ => None,
    }
}

/// D3 ★ **期限已经过了 ⇒ 一个字节都不发**（同 `src/comms/inward/chan.ts`「已经过了 ⇒ 一个字节都不发」）；
/// 还没过 ⇒ 恰好发一行（正控：同一个对端、同一个读法认得出一行）。
#[tokio::test]
async fn an_expired_deadline_sends_nothing() {
    let origin = Origin::named("dl1-d3-expired");
    let _g = inbound_client::local_origin_test_lock();
    let (client, mut peer) = local_channel_for_test(&["history-tail"]);
    let gone = Deadline::within(Duration::ZERO);
    let err = tail(&origin, "/p/s.jsonl", 10, None, gone)
        .await
        .expect_err("期限已过却问成了");
    assert_eq!(
        err,
        copy_text(
            "rsFrameQuery.call.overdue",
            &[
                ("who", &who(&origin)),
                ("dur", &copy_core::format_elapsed(Duration::ZERO))
            ]
        )
    );
    assert!(
        next_request(&mut peer, Duration::from_millis(150))
            .await
            .is_none(),
        "期限已过还是发出去了"
    );

    // 正控：期限还远 ⇒ 恰好一行、就是这一问。
    let c = client.clone();
    let o = origin.clone();
    let asking = tokio::spawn(async move {
        tail(
            &o,
            "/p/s.jsonl",
            10,
            None,
            Deadline::within(Duration::from_secs(5)),
        )
        .await
    });
    let req = next_request(&mut peer, Duration::from_secs(5))
        .await
        .expect("期限还远却一行都没发");
    assert_eq!(req["cmd"], "history-tail");
    assert_eq!(
        req["machine"],
        origin.to_string(),
        "问那台没经本机后端转：{req}"
    );
    c.route_reply(
        req["id"].as_str().expect("id"),
        true,
        None,
        None,
        None,
        Some(
            json!({"total": 3, "tail_from": 0, "split_at": 0, "end": 30, "how": "tail", "from": 0,
            "rows": [], "next": 30, "eof": true,
            "held": {"path": "/p/s.jsonl", "next": 3, "next_byte": 30, "mark": ""}}),
        ),
    );
    assert!(asking.await.expect("task").is_ok());
    assert!(
        next_request(&mut peer, Duration::from_millis(150))
            .await
            .is_none(),
        "一问发了不止一行"
    );
    inbound_client::unregister(&client);
}

/// 那台拒了：句子就是它那一句（不在前面接「谁查询失败 ·」），码 · 复制详情是它交来的那一份原样（壳不拆、不补）。
#[tokio::test]
async fn a_refusal_says_the_peer_sentence_and_carries_its_detail() {
    let origin = Origin::named("said3-refused");
    let _g = inbound_client::local_origin_test_lock();
    let (client, mut peer) = local_channel_for_test(&["machines-read"]);
    let o = origin.clone();
    let asking = tokio::spawn(async move {
        call(
            &o,
            "machines-read",
            json!({}),
            None,
            Deadline::within(Duration::from_secs(5)),
        )
        .await
    });
    let req = next_request(&mut peer, Duration::from_secs(5))
        .await
        .expect("一行都没发");
    assert_eq!(
        req["machine"],
        origin.to_string(),
        "问那台没经本机后端转：{req}"
    );
    let wrote = copy_core::detail::Detail::new()
        .item(copy_core::detail::Label::Raw, "disk full")
        .render();
    client.route_reply(
        req["id"].as_str().expect("id"),
        false,
        Some("write_failed".into()),
        Some("机器表写不进去".into()),
        Some(wrote.clone()),
        None,
    );
    let e = asking.await.expect("task").expect_err("拒了却成了");
    assert_eq!(e.said, "机器表写不进去");
    assert_eq!(e.code, "write_failed");
    assert_eq!(e.detail, wrote, "那台写的详情没原样带上");
    inbound_client::unregister(&client);
}

/// D4 ★ **本模块只用、不造**：`Deadline` 的构造恰好一处（`within`），生产段零处另起截止时刻
/// （`Instant::now() +` 恰好一处且在 `within` 里）；出口函数的签名里零个 `Duration` 形参（期限一律是 `Deadline`）。
/// 正控：同一识别器在合成语料里认得出一个带 `Duration` 形参的出口、一处多出来的 `now() +`。
#[test]
fn this_module_uses_the_deadline_it_is_given_and_never_makes_one() {
    let prod = guard_core::strip_comment_lines(&guard_core::production_code(include_str!(
        "../../../src/frontend/shell/src/frame_query.rs"
    )));
    let adds = |code: &str| code.matches("Instant::now() +").count();
    // 字段是私有的 ⇒ 结构体字面量只可能写在本文件里；`until: tokio` 恰好两处 = 字段定义一处 ＋ 构造一处
    //   （`history-read` 入参那一格也叫 `until`，是字节偏移，不是这一个）。
    let builds = |code: &str| code.matches("until: tokio").count();
    let duration_params = |code: &str| -> Vec<String> {
        code.split("pub(crate) async fn ")
            .skip(1)
            .filter_map(|f| {
                let sig = f.split('{').next()?;
                sig.contains(": Duration")
                    .then(|| f.split('(').next().unwrap_or("").to_string())
            })
            .collect()
    };
    assert_eq!(
        adds(&prod),
        1,
        "起算截止时刻的地方不是恰好一处（只许在 `Deadline::within` 里）"
    );
    assert_eq!(
        builds(&prod),
        2,
        "`Deadline` 的构造不是恰好一处（`until:` 应是字段定义 ＋ 构造各一处）"
    );
    let within = guard_core::find_pinned(&prod, "pub(crate) fn within(")
        .unwrap_or_else(|e| panic!("`Deadline::within` 不是恰好一处：{e}"));
    let body = &prod[within..within + prod[within..].find("\n    }\n").expect("within 的函数体")];
    assert_eq!(adds(body), 1, "那唯一一处起算不在 `within` 里");
    assert_eq!(
        duration_params(&prod),
        Vec::<String>::new(),
        "这几个出口又收 `Duration` 了 —— 期限得是发起方造好的 `Deadline`"
    );
    // 正控
    let synthetic = "pub(crate) async fn page(o: &Origin, budget: Duration) -> R {\n    let u = Instant::now() + budget;\n}\n";
    assert_eq!(
        duration_params(synthetic),
        vec!["page".to_string()],
        "识别器认不出 `Duration` 形参"
    );
    assert_eq!(adds(synthetic), 1, "识别器认不出 `now() +`");
}

/// D5 登记表：**造期限的那一手**（`Deadline::within(` 的调用点，按「所在函数」记）。每行写理由。
/// 多一处 = 又长出一个发起点（进表、写这件事是什么、值给多少）；少一处 = 那件事不再有期限了（或者搬了家没改表）。
const DEADLINE_MAKERS: &[(&str, &str, usize, &str)] = &[
    // `tasks.rs` 那一行摘了：monitor 那份任务 notify 删了，不再问 `tasks-list`。
    (
        "stream_source/snapshot.rs",
        "fetch_snapshot",
        2,
        "快照是两件事：先问（一问，连第一页正文，`PAGE_BUDGET`）· 剩下的正文（分页，问过之后按还差的字节数给 `read_budget`）",
    ),
    (
        "filewin/entry.rs",
        "machine_names",
        1,
        "开文件窗口那一刻：问一次本机后端各台此刻的成品（「复制到另一台」那一列，一问，5 秒）",
    ),
    (
        "lib.rs",
        "bring_terminal_to_front",
        1,
        "↗ 拉前会话的终端窗口：问本机后端一次这条会话在这台电脑上的哪儿（`session-window`，一问，15 秒）",
    ),
    (
        "backend_control.rs",
        "wake_backend_feed",
        1,
        "［重新连接］一台：请本机后端叫醒那台的常驻流（`machine-wake`，一问，10 秒）；拒了那一句回给界面",
    ),
    // LOC1a / LOC1b 新长的四个发起点（各自带着自己的值，DL1 只把形状换成 `Deadline`）：
    // acct-iso 两问那两个发起点摘了：界面经通道直问（`src/frontend/ui/acct-iso-reads.ts`），期限在那边造。
    // 在那台分叉一条会话那一行摘了：monitor 不再发（界面经通道直说 `session-fork`，期限在界面那一手造）。
    // 远端钩子诊断那一行摘了：monitor 不再问（界面经通道直问 `hooks-diag`，期限在界面那一手造）。
    // MCP 列表那一行摘了：界面经通道直问（`src/frontend/ui/mcp-reads.ts`），期限在那边造。
    // 列远端 tmux 会话那一行（monitor 问那台后端 `tmux-list`）摘了：界面经通道直问（`src/frontend/ui/tmux-reads.ts`），期限在那边造。
];

/// 一份生产段里 `Deadline::within(` 的每一处，按「所在的最近一个 `fn` 名」记账（定义那一行不算；「按所在函数 × 处数」的登记表）。
fn deadline_makers(file: &str, prod: &str) -> Vec<(String, String)> {
    let code = guard_core::strip_comment_lines(prod);
    let mut out = Vec::new();
    let mut current_fn = String::new();
    for line in code.lines() {
        let t = line.trim_start();
        if let Some((head, rest)) = t.split_once("fn ") {
            if head
                .split_whitespace()
                .all(|w| matches!(w, "pub" | "pub(crate)" | "async" | "const" | "unsafe"))
            {
                current_fn = rest
                    .chars()
                    .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                    .collect();
            }
        }
        for _ in 0..t.matches("Deadline::within(").count() {
            out.push((file.to_string(), current_fn.clone()));
        }
    }
    out
}

/// D5 ★ **造期限的调用点 == 登记表**（两向，按所在函数与处数）。
/// 正控：合成语料里多种一处必被认出、且认对所在函数。
#[test]
fn every_deadline_is_made_where_its_job_begins_and_only_there() {
    let root = guard_core::addr::shell_src_root();
    let mut got: Vec<(String, String)> = Vec::new();
    let mut scanned = 0usize;
    for (path, file_text) in guard_core::scan_tree_excluding(&root, &["rs"], &[]) {
        scanned += 1;
        let rel = path
            .strip_prefix(&root)
            .unwrap_or(&path)
            .to_string_lossy()
            .replace('\\', "/");
        got.extend(deadline_makers(
            &rel,
            &guard_core::production_code(&file_text),
        ));
    }
    assert!(
        scanned > 100,
        "只扫到 {scanned} 份 monitor 源码 —— 遍历坏了"
    );
    let mut want: Vec<(String, String)> = DEADLINE_MAKERS
        .iter()
        .flat_map(|(f, func, n, _)| std::iter::repeat_n((f.to_string(), func.to_string()), *n))
        .collect();
    got.sort();
    want.sort();
    assert_eq!(
        got, want,
        "造 `Deadline` 的地方与登记的发起点对不上。\n\
         多出来的 ⇒ 新长了一个发起点：进 `DEADLINE_MAKERS`、写清这件事是什么、值给多少；\n\
         少了的 ⇒ 那件事不再在开头造期限了（分页读会退回每页重新计时）"
    );
    let synthetic = "pub(crate) async fn fetch_x() {\n    let d = frame_query::Deadline::within(PAGE_BUDGET);\n}\n";
    assert_eq!(
        deadline_makers("x.rs", synthetic),
        vec![("x.rs".to_string(), "fetch_x".to_string())],
        "识别器瞎了 —— 上面那条相等不可信"
    );
}

/// D5b ★ **分页读的那两件，期限在翻页循环之外造**（第一页之前一次）—— 造在循环里就是每页重新计时，
/// 而 D5 按「所在函数 × 处数」数不出这一形（搬进循环处数不变）。
/// 正控：同一个找法在一份把造期限挪进循环的合成函数上报出来。
#[test]
fn paged_jobs_make_their_deadline_before_the_first_page() {
    // `(源码, 函数头, 翻页循环的起头)`：循环起头取各自生产代码里那一行的原文。
    // 历史浏览器读整份那一件进了界面，后来查看器改成骨架 ＋ 按视口取（`src/frontend/ui/features/sessions/record/record-reads.ts::readRange`），整份读这件事没了。
    let snapshot_src = guard_core::addr::stream_source_file("snapshot.rs");
    let cases: [(&str, &str, &str); 1] =
        [(&snapshot_src, "async fn fetch_snapshot(", "'read: loop ")];
    fn made_after_loop(prod: &str, head: &str, loop_head: &str) -> Result<bool, String> {
        let at = guard_core::find_pinned(prod, head)?;
        let rest = &prod[at..];
        let end = rest[1..]
            .find("\nasync fn ")
            .into_iter()
            .chain(rest[1..].find("\nfn "))
            .chain(rest[1..].find("\npub"))
            .min()
            .map_or(rest.len(), |e| e + 1);
        let body = guard_core::strip_comment_lines(&rest[..end]);
        let last_make = body
            .rfind("Deadline::within(")
            .ok_or_else(|| format!("`{head}` 里一处造期限都没有"))?;
        let first_loop = body
            .find(loop_head)
            .ok_or_else(|| format!("`{head}` 里找不到翻页循环 `{loop_head}`"))?;
        Ok(last_make > first_loop)
    }
    for (src, head, loop_head) in cases {
        let prod = guard_core::production_code(src);
        assert_eq!(
            made_after_loop(&prod, head, loop_head),
            Ok(false),
            "`{head}` 的期限造在翻页循环里（或找不到）—— 每页重新计时回来了"
        );
    }
    let synthetic = "async fn fetch_snapshot(x: u8) {\n    'read: loop {\n        let d = Deadline::within(PAGE_BUDGET);\n    }\n}\n";
    assert_eq!(
        made_after_loop(synthetic, "async fn fetch_snapshot(", "'read: loop "),
        Ok(true),
        "识别器瞎了 —— 上面那条不可信"
    );
}

/// D6 分页读的总时限：下界是一页的期限、随字节数单调、在两个字节上限处等于手算的秒数
/// （历史浏览器 256 MiB ⇒ 60 ＋ 512 = 572 s；快照 512 MiB ⇒ 60 ＋ 1024 = 1084 s）；（读整段那一件随子 agent 那条命令进了后端。）
#[test]
fn the_read_budget_grows_with_the_bytes_from_one_page_up() {
    assert_eq!(read_budget(0), PAGE_BUDGET);
    assert_eq!(read_budget(1), PAGE_BUDGET + Duration::from_secs(1));
    assert!(read_budget(10 << 20) < read_budget(11 << 20));
    assert_eq!(read_budget(256 << 20), Duration::from_secs(572));
    assert_eq!(read_budget(512 << 20), Duration::from_secs(1084));
}

/// 分页读假定的最低速率只住 `cmd_wire::files::RELAY_FLOOR_BPS` 一处：总时限照它算，本模块生产段不另写速率
/// （没有名字里带 `FLOOR` / `BPS` 的常量，也没有那个值的字面写法）。
#[test]
fn the_read_floor_is_the_relay_floor_of_cmd_wire() {
    let prod = guard_core::strip_comment_lines(&guard_core::production_code(include_str!(
        "../../../src/frontend/shell/src/frame_query.rs"
    )));
    let own: Vec<&str> = prod
        .lines()
        .filter(|l| {
            (l.contains("const ") && (l.contains("FLOOR") || l.contains("BPS")))
                || l.contains("512 * 1024")
                || l.contains("524288")
                || l.contains("524_288")
        })
        .collect();
    assert_eq!(
        own,
        Vec::<&str>::new(),
        "壳里另写了一个速率，取 cmd-wire 那一个"
    );
    assert!(
        prod.contains("cmd_wire::files::RELAY_FLOOR_BPS"),
        "总时限没照 cmd-wire 的 RELAY_FLOOR_BPS 算"
    );
}

/// ★跨语言金样的 monitor 那一侧：后端 `history-read` 真出的逐行成品
/// （`tests/__fixtures__/record-reads.golden.json`，后端 `read_face_tests.rs` 钉着它 == 帧面现打）
/// 按 `cmd-wire` 的类型解开、经 [`rows_of`] 读得懂：可计行三条、末端是原始字节、不进界面的那条没有成品、`cwd` 与成品原样转交。
#[test]
fn the_snapshot_rows_of_the_golden_decode_through_rows_of() {
    let golden: Value =
        serde_json::from_str(include_str!("../../__fixtures__/record-reads.golden.json"))
            .expect("金样不是合法 JSON");
    let page: cmd_wire::sessions::record::HistoryRead =
        serde_json::from_value(golden["history-read"].clone()).expect("按类型解不开");
    let rows = rows_of(page.rows).expect("一行成品认不出");
    assert_eq!(
        rows.iter().map(|r| r.end).collect::<Vec<_>>(),
        vec![Some(54), Some(152), Some(273)]
    );
    assert!(rows[0].record.is_none(), "不进界面的元数据记录不该带成品");
    assert_eq!(rows[1].cwd.as_deref(), Some("/w"));
    let m: Value = serde_json::from_str(rows[1].record.as_ref().unwrap().0.get()).unwrap();
    assert_eq!(
        m, golden["history-read"]["rows"][1]["record"],
        "成品没原样转交"
    );
    // 反向：记录那一格不是一团 ⇒ 认不出（不猜）。
    let odd: cmd_wire::sessions::record::ReadRow =
        serde_json::from_value(serde_json::json!({"end": 1, "hash": 1, "record": "x"})).unwrap();
    assert!(rows_of(vec![odd]).is_none());
}

/// ★ 旁路快照那一页（`read_page` → `history-read`）交「折起那一行」那份声明：就是 `src/shared/views/folded-record.json`
/// （界面 `record-reads.ts` 用同一份），放在请求信封的 `view` 那一格、不进 `args`。
#[tokio::test]
async fn the_snapshot_page_carries_the_folded_view_from_the_shared_file() {
    let origin = Origin::named("proj6-folded-view");
    let _g = inbound_client::local_origin_test_lock();
    let (client, mut peer) = local_channel_for_test(&["history-read"]);
    let o = origin.clone();
    let asking = tokio::spawn(async move {
        read_page(
            &o,
            "/p/s.jsonl",
            0,
            Some(90),
            Deadline::within(Duration::from_secs(5)),
        )
        .await
    });
    let req = next_request(&mut peer, Duration::from_secs(5))
        .await
        .expect("一行都没发");
    let shared: Value =
        serde_json::from_str(include_str!("../../../src/shared/views/folded-record.json"))
            .expect("那份声明是 JSON");
    assert_eq!(req["cmd"], "history-read");
    assert_eq!(
        req["machine"],
        origin.to_string(),
        "旁路快照问那台没经本机后端转：{req}"
    );
    assert_eq!(req["view"], shared, "旁路快照没交那份声明：{req}");
    assert!(req["args"].get("view").is_none(), "声明塞进了 args");
    client.route_reply(
        req["id"].as_str().expect("id"),
        true,
        None,
        None,
        None,
        Some(json!({"rows": [], "next": 90, "eof": true})),
    );
    assert!(asking.await.expect("task").is_ok());
    inbound_client::unregister(&client);
}
