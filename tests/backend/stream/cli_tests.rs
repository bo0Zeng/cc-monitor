//! # （CLI 面从帧命令派生，几个口翻译成同一套内部调用）
//!
//! 核原文：「帧命令会派生出同名的 CLI 面」；「CLI 面从帧命令表自动派生」——
//! 闸门与分派同源、帧命令要么上 CLI 要么写明理由、CLI 入口只经注册表、探测口报的就是它能派发的，判的正是这件事。
//! 「CLI 入口不借用帧入口的安全理由」那一条没有设计原文，守的是生产头注里那段散文。〔JA1 点址 2026-09-24〕

/// 子命令全集：手写的那几条（`stream::oneshot::all()` 的先后）在前，派生的那一面照 `commands_in(FEATURES)` 的先后。进程里头一次问时算一次。
/// 读者都是判据（版本号指纹 · 命令目录 · ccm 旗标对拍）；产品里的闸门逐个词问 [`is_subcommand`]。
pub(crate) fn subcommands() -> &'static [&'static str] {
    static ALL: std::sync::OnceLock<Vec<&'static str>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| {
        crate::stream::oneshot::all()
            .map(|(n, ..)| n.to_string())
            .chain(
                crate::stream::inbound::registry::commands_in(
                    crate::stream::inbound::registry::FEATURES,
                )
                .filter(|s| cli_exposed(s))
                .map(|s| flag_of(s.name)),
            )
            .map(|f| &*f.leak())
            .collect()
    })
}

/// 子命令集合 ＝ 手写的一次性表（`stream::oneshot::all()`：名字 · 用法 · 一句话 · 实现一行）∪ 帧命令派生的 CLI 面，
/// 两半不交、没有重名；闸门（`is_query_mode`）认的就是这一份。
#[test]
fn the_subcommands_are_the_oneshot_table_plus_the_derived_cli_face() {
    let oneshots: Vec<String> = crate::stream::oneshot::all()
        .map(|(t, ..)| t.to_string())
        .collect();
    let derived: Vec<String> =
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
            .filter(|s| cli_exposed(s))
            .map(|s| flag_of(s.name))
            .collect();
    assert!(
        oneshots.len() >= 5 && derived.len() >= 5,
        "一次性表 {} 条 · 派生 {} 条 —— 本断言在空转",
        oneshots.len(),
        derived.len()
    );
    let both: Vec<&String> = oneshots.iter().filter(|t| derived.contains(t)).collect();
    assert!(
        both.is_empty(),
        "这几条同时在一次性表与派生的 CLI 面上：{both:?} —— 谁先谁后决定了调用方拿到哪一种信封，删掉表里那一行"
    );
    let mut want: Vec<String> = oneshots.into_iter().chain(derived).collect();
    want.sort();
    let mut got: Vec<String> = subcommands().iter().map(|s| s.to_string()).collect();
    got.sort();
    assert_eq!(got, want, "`subcommands()` 不是一次性表 ∪ 派生的 CLI 面");
    let mut dedup = got.clone();
    dedup.dedup();
    assert_eq!(dedup.len(), got.len(), "子命令里有重名");
    for t in &got {
        assert!(is_subcommand(t), "`{t}` 在集合里，`is_subcommand` 却不认");
        assert!(
            is_query_mode(std::slice::from_ref(t)),
            "`{t}` 不进一次性查询 —— 它会静默变成起了个流"
        );
    }
    assert!(!is_subcommand("--some-future-flag"));
}

/// 入口交给 ccm 分流的那一问（`stream::entry::is_backend_word`）就是闸门：子命令 ∪ 流旗标，不认的词不认、ccm 自己的词不认。
/// 认不认一个词要先问 ccm 认不认（派生的名字不许占 ccm 的词），ccm 那一问不许再绕回来问后端：一个没人认的词得当场答出来。
#[test]
fn the_ccm_side_asks_the_gate_for_backend_words() {
    use crate::ccm_line::argv;
    use crate::stream::entry::is_backend_word;
    for t in subcommands()
        .iter()
        .chain(crate::wire::cli_words::STREAM_FLAGS)
    {
        assert!(is_backend_word(t), "`{t}` 是后端的词，ccm 那一侧不认");
        assert!(!argv::is_ccm_word(t), "`{t}` 同时是 ccm 的词");
    }
    for w in ["--some-future-flag", "--ccm-nope=1", "bare"] {
        assert!(
            !is_backend_word(w),
            "`{w}` 没人认，ccm 那一侧却当它是后端的词"
        );
        assert!(!argv::is_ccm_word(w));
        assert!(!is_subcommand(w));
    }
    for w in argv::RIGHT_WORDS {
        assert!(
            argv::is_ccm_word(w),
            "`{w}` 在 ccm 的右边词表里，`is_ccm_word` 不认"
        );
        assert!(!is_backend_word(w), "`{w}` 是 ccm 的词，不该是后端的词");
    }
}

/// 未知 `--flag` 不许把后端踢出流模式（新版 monitor 发给旧版后端的那种）：踢进查询模式 ⇒ exit 2、无 hello ⇒ monitor 重连死循环。
#[test]
fn an_unknown_flag_does_not_kick_the_backend_out_of_stream_mode() {
    let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert!(!is_query_mode(&v(&["--some-future-flag"])));
    assert!(!is_query_mode(&v(&["--a", "--b"])), "多个未知 flag 同理");
}

/// 未知**裸参数**仍进查询那一支报错 —— 那是明确的调用错误。
#[test]
fn an_unknown_bare_argument_still_goes_to_the_error_path() {
    let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert!(is_query_mode(&v(&["/some/path"])));
    assert!(is_query_mode(&v(&["--future", "bare"])));
}

/// 删掉的一次性子命令（帧面早有同义的帧命令）。**异源**：手抄的名单，不从任何生产表派生。
const RETIRED_ONESHOTS: &[&str] = &[
    "--read-session",
    "--read-session-tail",
    "--read-session-from-offset",
    "--search",
    "--list-accounts",
    "--session-accounts",
    "--list-user-inputs",
    "--find-in-session",
    "--account-trust",
    "--account-trust-zero",
    "--list-projects",
    "--list-sessions",
    "--fork-session",
];

/// CLI 独有子命令的全集（公共的 `--commands` ＋ 各功能登的）：名字一个不多一个不少，同名不许出现两次。
#[test]
fn the_cli_only_subcommands_are_these() {
    let mut got: Vec<&str> = crate::stream::oneshot::all().map(|(n, ..)| *n).collect();
    got.sort_unstable();
    let mut want = vec![
        "--commands",
        "--answer-hook",
        "--place-self",
        "--unplace-self",
        "--tmux-notify",
        "--resident-call",
        relay_route_core::RESIDENT_ENSURE,
        relay_route_core::RESIDENT_STOP,
    ];
    want.sort_unstable();
    assert_eq!(got, want);
}

/// 删掉的那几条不再是子命令：单敲照「不认识的 flag」进流模式；带裸参数敲 ⇒ stderr 一行 `unknown_command`、退出 2。
#[test]
fn retired_oneshot_subcommands_answer_unknown_command() {
    for f in RETIRED_ONESHOTS {
        assert!(!is_subcommand(f), "`{f}` 还是子命令");
        assert!(
            crate::stream::oneshot::oneshot(f).is_none(),
            "`{f}` 还在一次性子命令的全集里"
        );
        assert!(!is_query_mode(&[f.to_string()]), "`{f}` 单敲还进查询模式");
        let args = vec![f.to_string(), "/x.jsonl".to_string()];
        assert!(is_query_mode(&args));
        let mut err: Vec<u8> = Vec::new();
        let rc = refuse_unknown_to(&args, &mut err, &crate::common::time::Tz::default());
        let line = String::from_utf8(err).unwrap();
        let v: serde_json::Value = serde_json::from_str(line.trim())
            .unwrap_or_else(|e| panic!("`{f}` 的失败不是一行 JSON（{e}）：{line}"));
        assert_eq!(
            (rc, v["code"].as_str()),
            (2, Some("unknown_command")),
            "`{f}`：{line}"
        );
    }
}

/// 留下的那几条照旧是子命令（一次性表或派生的 CLI 面）。异源：手抄。
#[test]
fn kept_oneshot_subcommands_are_still_subcommands() {
    for f in [
        "--resident-ensure",
        "--resident-stop",
        "--tmux-notify",
        "--place-verdict",
        "--assets-catalog",
        "--assets-catalog-merge",
        "--quota-read",
        "--quota-probe",
        "--rotation-view",
        "--rotation-use-now",
        "--history-branch",
    ] {
        assert!(
            crate::stream::oneshot::oneshot(f).is_some() || handles(f),
            "`{f}` 没有落点"
        );
    }
}
use super::*;
use crate::wire::cli_args::{
    read_input, MAX_ARGS_B64_LEN, MAX_CLI_STDIN, STDIN_LINE_FLAG, STDIN_QUIET,
};
use crate::wire::detail::failed_of;

/// 帧面有、CLI 面没有的命令，**逐条登记理由**（另两种写在那条命令的登记行上：`.stream_only(..)` 「结构上答不了」·
/// `.ui_only(..)` 「只有界面用得着」，理由同样是数据；这张只收帧面硬臂与占了 ccm 的词那几条）。
///
/// 把「为什么这条不上」写成**数据**，
/// 好让机检对着它比 —— 散文里说一遍，下一个人加命令时看不见。
const NOT_ON_CLI: &[(&str, &str)] = &[
    // 两台之间复制一组：要拨两台、写本机暂存，进度走发起它的那条流连接（`files_batch` 帧）。
    (
        "transfer-copy",
        "进度帧走发起它的那条流连接，撤要同一个进程里那一份票表（`files-batch-stop`）；\
         一次性进程「1 请求 1 响应 1 退出」里没有那条流、也没有第二个问得到它的口 ⇒ 结构上答不了。",
    ),
    // 在 app 里登录一个号：作业跟着**发起它的那条流连接**走（连接断了 ⇒ 杀登录子命令），作业收了推一帧给那条连接。
    (
        "login-start",
        "作业进的是常驻进程里那一份作业表，跟着发起它的那条流连接活（连接断 ⇒ 杀登录子命令）；\
         一次性进程「1 请求 1 响应 1 退出」退出那一刻作业就跟着没了，粘码那一步永远找不到它 ⇒ 结构上答不了。",
    ),
    // 答题 hook 挂一条待答请求：挂的那条跟着**发起它的那条流连接**走（连接断了 ⇒ 撤，那正是「终端那边先答了」的信号）。
    (
        "needs-ask",
        "挂进的是常驻进程里那一份登记表，挂着的那条跟着发起它的那条流连接活（hook 那一头走了 ⇒ 连接断 ⇒ 撤）；\
         一次性进程「1 请求 1 响应 1 退出」里那张表只有它自己、没有任何出口答得到它 ⇒ 结构上答不了。\
         hook 那一侧要的是 `--answer-hook`（它自己连常驻套接字发这一条）。",
    ),
    // 测试连接边拨边推进度：那几格走**本连接的应答通道**（`probe` 帧，界面订 `probe-progress/<票>`）。
    (
        "files-browse",
        "名单记在发起它的那条流连接名下、连接断了摘掉（各条连接的并集被盯着）；一次性进程「1 请求 1 响应 1 退出」\
         交了名单也随进程一起没了、盯不了任何东西 ⇒ 开 CLI 口只会回一个假装挂上了的应答。文件窗口经常驻后端的帧面交。",
    ),
    (
        "remote-probe",
        "它的进度格（握手那几行 · 走完的那几段 · 结局）是往**发起它的那条流连接**的应答通道推的帧；一次性进程「1 请求 1 响应 1 退出」\
         没有那条通道，结局也在进度流里而不在应答里 ⇒ 开 CLI 口只会回一个空应答。测一台：设置页的「测试连接」（经常驻后端的帧面）。",
    ),
    // 终端实时预览三条：画面帧往**订它的那条流连接**的应答通道推，订阅活到退订或连接走；一次性进程「1 请求 1 响应 1 退出」没有那条通道 ⇒ 只上帧面。
    (
        "terminal-follow",
        "订阅之后的画面帧（`terminal_screen`）是往发起它的那条流连接的应答通道推的，订阅活到退订 / 连接走；一次性进程没有那条通道，\
         回完应答就退、订阅当场没了 ⇒ 开 CLI 口只会回一个空应答。命令行看一眼画面用 `--terminal-preview`。",
    ),
    ("stream-watch", "改的是某条流连接自己那份 watcher 的名单；一次性进程里没有流 ⇒ 只上帧面。"),
    ("terminal-follow-ack", "回执的是某条流连接上的那张票；一次性进程里没有票 ⇒ 同 `terminal-follow` 只上帧面。"),
    ("terminal-unfollow", "退订的是某条流连接上的那张票；一次性进程里没有票 ⇒ 同 `terminal-follow` 只上帧面。"),
    (
        "cancel",
        "它取消的是**同一条连接上在飞的另一条命令**。一次性 exec 是「1 请求 1 响应 1 退出、\
         无 request-id」⇒ 本进程里没有第二条命令可取消，\
         给它开 CLI 口只会回一条永远找不到目标的应答。要停一条 CLI 命令：杀那个进程。",
    ),
    (
        "ccm-probe",
        "派生名 `--ccm-probe` 是 ccm 自己的诊断口（同 `ccm-print`）；CLI 上要这几行就敲 `ccm --ccm-probe`，同一个函数。",
    ),
    (
        "ccm-print",
        "派生名 `--ccm-print` 是 ccm 自己的诊断口；二进制叫 `ccm` 时后端按子命令集合分流，占了它就把 `ccm --ccm-print` 抢进后端。",
    ),

];

/// ★ 帧面的每一条命令，**要么有 CLI 入口，要么在 [`NOT_ON_CLI`] 里写明为什么没有**。
///
/// 钉的是**集合**，不是「加了 `--launch`」—— 后者选哪几条是我的主观，前者是数据对数据的镜子：
/// 以后帧面加一条命令，CLI 面不跟、又不写理由，这里就红。
#[test]
fn every_wire_command_is_either_on_the_cli_or_has_a_written_reason() {
    let mut exposed: Vec<&str> = Vec::new();
    let mut withheld: Vec<&str> = Vec::new();
    for spec in
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
    {
        if cli_exposed(spec) {
            exposed.push(spec.name);
        } else {
            withheld.push(spec.name);
        }
    }
    assert!(
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
            .count()
            >= 5,
        "编进来的命令只有 {} 条 —— 本断言在空转",
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
            .count()
    );
    // ① 上了 CLI 面的，`spec_for` 必须真能查回来（否则 `run` 会落进 unknown_command）。
    for name in &exposed {
        let flag = flag_of(name);
        assert!(
            spec_for(&flag).is_some(),
            "{name} 判为上 CLI 面，但 `spec_for({flag})` 查不到 —— 入口是断的"
        );
    }
    // ② 没上的，必须逐条有理由；且理由表里不许有**已经上了**的命令（那种是过期的理由）。
    //    理由三处：这张 `NOT_ON_CLI` · 登记行上的 `.stream_only(..)` / `.ui_only(..)` · 登记行上的 `.local_only()`（分不出谁在敲）。
    let reasons: Vec<&str> = NOT_ON_CLI
        .iter()
        .map(|(n, _)| *n)
        .chain(withheld_on_the_registry_line().map(|s| s.name))
        .chain(
            crate::stream::inbound::registry::commands_in(
                crate::stream::inbound::registry::FEATURES,
            )
            .filter(|s| s.local_only)
            .map(|s| s.name),
        )
        .collect();
    let mut missing: Vec<&&str> = withheld.iter().filter(|n| !reasons.contains(n)).collect();
    missing.sort();
    assert!(
        missing.is_empty(),
        "这些帧面命令没有 CLI 入口，也没写为什么：{missing:?}\n\
             要么让它上 CLI 面，要么进 `NOT_ON_CLI` 写明理由（写「以后再说」不算理由）。"
    );
    let stale: Vec<&&str> = reasons.iter().filter(|n| exposed.contains(n)).collect();
    assert!(
        stale.is_empty(),
        "`NOT_ON_CLI` 里这些命令**今天已经上了** CLI 面：{stale:?} —— 理由过期了，删掉它。"
    );
    // ③ 理由表里每一条都得是帧面上还在的命令：命令删了、理由还留着 ⇒ 读的人以为它还在（第二个前端照这张表判「哪条只有帧面」）。
    let gone: Vec<&&str> = reasons
        .iter()
        .filter(|n| !exposed.contains(n) && !withheld.contains(n))
        .collect();
    assert!(
        gone.is_empty(),
        "理由表里这些命令帧面上已经没有了：{gone:?} —— 连同理由删掉"
    );
}

/// ★ 上一条的另一半：**CLI 入口不许自己实现命令**。
///
/// 上一条钉的是「集合对上了」，钉不住「它跑的是同一个函数」—— CLI 分支里自己拼一套
/// tmux 调用，集合照样对得上。所以这里钉**数据流**：本模块的生产段
/// 不许出现任何一个具体处理器的路径，唯一的出口是 `commands_in(FEATURES)` 上那条 `spec.run`。
///
/// ⚠ 与它互补的是后端 clippy 起进程那一组：
/// 真去起了进程而没在调用点放行，clippy 会红。两条各挡一种绕法。
#[test]
fn the_cli_entry_never_names_a_concrete_handler() {
    let raw = include_str!("../../../src/backend/stream/cli.rs");
    let prod = guard_core::production_code(raw);
    for banned in [
        "control::sessions::launch::",
        "control::sessions::terminals::kill::",
        "Command::new(",
    ] {
        assert!(
            !prod.contains(banned),
            "CLI 入口的生产段出现了 {banned:?} —— 那是绕开 `commands_in(FEATURES)` 自己接了一条实现。\n\
                 本模块的唯一出口是 `spec.run`；要改某条命令的行为，改它在 `commands_in(FEATURES)` 上那条登记。"
        );
    }
    assert!(
        prod.contains("invoke(spec.run, &crate::stream::inbound::hands(Some(own)))")
            && prod.contains("Prepared::Blocking(f)) => f(req)")
            && prod.contains("Prepared::Async(f)) => f(req).await"),
        "派发不再直接跑 `spec.run` 了 —— 「一份实现，两个入口」这个支点断在这里"
    );
}

/// ★ 探测口报的命令集合 **== 它真能派发的集合**。
///
/// 失效方式很具体：有人在 `probe()` 里手抄一份清单。那样加命令时它不报错，
/// 只是**开始说谎** —— 而 skill 按它的话决定走不走新路 ⇒ 静默降级，没有任何报错。
#[test]
fn the_probe_reports_exactly_what_it_can_dispatch() {
    let raw = guard_core::production_code(include_str!("../../../src/backend/stream/cli.rs"));
    assert!(
        !raw.contains("\"--launch\"") && !raw.contains("\"--terminal-end\""),
        "`probe()` 里出现了硬编码的命令字面量 —— 清单必须从 `commands_in(FEATURES)` 派生"
    );
    let reported: Vec<String> =
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
            .filter(|s| cli_exposed(s))
            .map(|s| flag_of(s.name))
            .collect();
    assert!(!reported.is_empty(), "探测口报空清单 —— 本断言在空转");
    for flag in &reported {
        assert!(
            spec_for(flag).is_some(),
            "探测口报了 {flag}，但 `run` 派发不了它 —— 探测口在说谎"
        );
    }
    // 反面：真能派发的，一条都不许漏报。
    for spec in
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
            .filter(|s| cli_exposed(s))
    {
        let flag = flag_of(spec.name);
        assert!(
            reported.contains(&flag),
            "{flag} 能派发却没进探测口清单 —— skill 会以为这台不支持它"
        );
    }
}

/// ★ **哪些命令不收输入 —— 登记在此，加一条就要来这儿被看一眼。**
///
/// ⚠ 本条的**上一版是恒真的**：那时 `reads_stdin` 就是 `!fields.is_empty()`，
/// 而判据写的是「`fields` 空 ⇒ 不读 stdin；非空 ⇒ 读」—— 两个分支各自是同一个表达式的
/// 复述，**永远不可能红**。`bus-list` 挂死那次它一声没吭。
/// ⇒ 现在钉的是**登记表与声明对不对得上**（两个独立来源），且真不真由行为判据验
///（`tests/e2e/backend-cc-bus.sh`：声明无输入的命令，stdin 不关时必须秒回）。
#[test]
fn the_no_input_commands_are_registered_and_declared_consistently() {
    /// 不收入方向载荷的命令。**加一条就来这里写一行**。
    ///
    /// `bus-list` 那一形：**无输入、有输出字段**，正是当年那个 `!fields.is_empty()` 代用品会判错的形状。
    ///
    /// `files-index-status` **同一形**：
    /// 它一个入参都没有（`cmd_wire::files::IndexStatusReq` 一个字段都没有），
    /// 出方向却有十个字段。声明成收输入 ⇒ `--files-index-status` 会挂在那儿等 EOF，
    /// 而它恰恰是「这台机器上的索引新鲜不新鲜」那条**探活式**问话。
    /// ⚠ 同族另外三条（`files-ls` / `files-stat` / `files-find`）**要**输入，不在这张表里。
    ///
    /// `exit-policy-read` 进来，**同一形**（无入参、有输出字段 `state` / `killOnExit` …）：
    /// 它是「那台机器上的值是什么」那一问，挂住等 EOF 就是把一句问话变成一次卡死。
    /// 同族 `exit-policy-set` 要输入（`killOnExit`），不在表里。
    /// `accounts-list` **出了这张表**：它从此收一格 `agent`（这次起会话的是哪一家，
    /// 并 apikey 表要看它）⇒ 要输入。
    const NO_INPUT_TODAY: &[&str] = &[
        // 整套 ccm skill 装到这台 / 看一眼：落点由这台自己算（skills 根），不收任何参数。
        "ccm-skill-install",
        "ccm-skill-state",
        // 账号库核对：只读，问的就是「这台」的账号库，不收参数。
        "accounts-verify",
        // 各账号共用的用户级 MCP 此刻的样子：同上，问的就是「这台」，不收参数。
        "accounts-mcp-read",
        // 这台上需手动的整份：问的就是「这台」此刻在等人的会话 · 计划格 · 会话外的，不收参数（手机一次问一台）。
        "sessions-needs",
        "bus-list",
        // `files-home`：问这台机器的 home，无入参、有输出字段 `path`。
        "files-home",
        // `bookmarks-read`：这台的书签，无入参、有输出字段 `dirs`（同族 `bookmarks-edit` 要输入，不在表里）。
        "bookmarks-read",
        "drift-report", // 这台后端的漂移账（纯读、不收输入）
        "exit-policy-read",
        "prefs-read",      // 这台的偏好（纯读、不收输入）
        "features-matrix", // 各台 × 各插件的成品（纯读、不收输入）
        "machines-read",   // 本机的机器表（纯读、不收输入）
        "machine-read",    // 机器表里每台此刻的状态（纯读、不收输入）
        "quota-read",      // 这台的额度账（纯读、不收输入）
        // `ccm-probe`：无入参（CLI 面没有，但「收不收输入」按帧面声明判）。
        "ccm-probe",
        "files-index-status",
        "ping",
        // 问这台机器登记了哪些插件市场：无入参，输出 `lines`。
        // 这台现扫一次资产、记进目录、回整份：无入参。
        "assets-catalog",
        // 列这台的 tmux 会话：无入参（问的就是「这台」）。
        // 列转发：无入参（问的就是本进程那张账）。
        "forward-list",
        // 这台的 cc-bus 钩子诊断：无入参（问的就是「这台」）。
        "hooks-diag",
        // 读回配置文件整份：无入参（问的就是「这台」那一份）。
        "profiles-read",
    ];
    let declared: Vec<&str> =
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
            .filter(|s| !s.takes_input)
            .map(|s| s.name)
            .collect();
    let mut want: Vec<&str> = NO_INPUT_TODAY.to_vec();
    want.sort();
    let mut got = declared.clone();
    got.sort();
    assert_eq!(
        got, want,
        "「不收输入」的命令集变了。\n\
             ⚠ 这不是改数字了事：一条**要**输入的命令若声明成不收，它的 `args` 永远是 {{}}；\n\
             一条**不要**输入的命令若声明成收，它会**挂在那儿等 EOF** —— \n\
             CLI 面是给第三方 skill 调的，那是所有失败里最坏的一种（`--ping` 与 `--bus-list` 各栽过一次）。"
    );
    assert!(!declared.is_empty(), "一条无输入命令都没有 —— 本断言在空转");
    // `run` 必须用的就是这个决定，不是另写一份判断。
    let prod = guard_core::production_code(include_str!("../../../src/backend/stream/cli.rs"));
    assert!(
        prod.contains("if reads_stdin(spec) {"),
        "`run` 不再按 `reads_stdin` 决定读不读 stdin —— 上面那条断言此刻钉的是一个没人用的函数"
    );
}

/// ★ 帧入口那条安全边界的**理由**不许被搬到这里。
///
/// 钉的不是「有没有写边界」（写段散文最容易过），而是**那句借来的依据不许出现** ——
/// 逼下一个人写他自己的理由。
#[test]
fn the_cli_entry_does_not_borrow_the_frame_entrys_boundary_reason() {
    let raw = include_str!("../../../src/backend/stream/cli.rs");
    // 下面两串是 `launch.rs` 那句依据的核心措辞（讲对端的 SSH 身份那句）。
    // ⚠ 本注释**刻意不复述它们** —— 复述一遍，本判据自己就会把自己判红。
    for borrowed in ["握着这台机器的 SSH 会话", "对端本来就握着"] {
        let hits = raw.matches(borrowed).count();
        assert!(
            hits <= 1,
            "本模块出现了 {borrowed:?} {hits} 次 —— 那是帧入口的依据。\n\
                 CLI 入口的调用方是本机任意进程，那条依据在这里不成立；写你自己的。\n\
                 （一次是本判据自己的字面量，多于一次就是被搬过来了。）"
        );
    }
    assert!(
        raw.contains("§安全边界"),
        "本模块没有 `§安全边界` 那一节 —— CLI 入口要写下它自己的理由"
    );
}

// ── 「只读一行 stdin」的入口 ─────────────────────────────
//
// 要求：「远端命令走 POSIX shell 管道 …… 远端登录 shell 是 fish 之类就不成立。
// 根治要给 CLI 面一个『只读一行 stdin』的入口」。capture 那一跳不关远端 stdin ⇒ 这个入口的全部价值是
// **读到换行就停、不再多要一个字节**（多要一个就挂住，与 `--ping` 那次同一族病）。

/// 读端：先交一段字节（按调用方的缓冲大小分几次交），交完**再被读就炸**
/// （代替「stdin 永远不关」—— 真管道上那一刻是永远挂住，测试里换成当场红）。
struct ThenPanic(Option<Vec<u8>>);
impl std::io::Read for ThenPanic {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let Some(mut bytes) = self.0.take() else {
            panic!("读过了第一行还在要字节 —— 真管道上这一刻就是永远挂住");
        };
        let n = bytes.len().min(buf.len());
        buf[..n].copy_from_slice(&bytes[..n]);
        let rest = bytes.split_off(n);
        if !rest.is_empty() {
            self.0 = Some(rest);
        }
        Ok(n)
    }
}

#[test]
fn the_one_line_entry_stops_at_the_newline_and_never_asks_for_another_byte() {
    let line = b"{\"path\":\"/\"}\n".to_vec();
    let got = read_input(std::io::BufReader::new(ThenPanic(Some(line.clone()))), true)
        .expect("一行入参读不出来");
    assert_eq!(got.trim(), "{\"path\":\"/\"}");
    // 阴性对照：默认那一形（读到 EOF）在同一个读端上**会**再要字节 —— 否则上面那条证明不了「只读一行」是旗标买来的。
    let default_form = std::panic::catch_unwind(|| {
        let _ = read_input(std::io::BufReader::new(ThenPanic(Some(line))), false);
    });
    assert!(
        default_form.is_err(),
        "读到 EOF 那一形居然也没再要字节 —— 读端替身坏了，上面那条是空转"
    );
    // 上限：没有换行、超过上限 ⇒ 拒（不截断），也不许一直读下去。
    let big = vec![b'x'; MAX_CLI_STDIN.as_len() + 10];
    let r = read_input(std::io::BufReader::new(ThenPanic(Some(big))), true);
    assert_eq!(
        r.map_err(|e| e.code),
        Err(Some("args_too_large".to_string()))
    );
    // 旗标字面量与 `asset_sync` 推那一趟拼的是同一个常量（远端认的就是它）。
    assert!(
        crate::assets::asset_sync::push_command().ends_with(&format!(
            " {}",
            shell_quote_core::posix_quote(STDIN_LINE_FLAG)
        ))
    );
}

// ── 第二个前端够得着 CLI 面：入参不再隐含「调用方写得了 stdin」 ─────────────
//
// 第二个前端的执行通道只有 stdout、写不了 stdin，而 CLI 面上要入参的命令占了绝大多数（出成品的 `history-read` 一族全在里面）。
// ⇒ 入参另有一个 argv 形的口（[`crate::wire::cli_words::ARGS_B64_FLAG`]），与 stdin 二选一；stdin 开着却一直不写，也得立即回码。

/// 读端：一直不给字节、也不关（真管道上「对面开着 stdin 不写」）。手里那个 `Sender` 一放，它就当 EOF 收尾 ——
/// 测试结束时放掉，免得线程一直挂着。
struct Silent(std::sync::mpsc::Receiver<()>);
impl std::io::Read for Silent {
    fn read(&mut self, _buf: &mut [u8]) -> std::io::Result<usize> {
        let _ = self.0.recv();
        Ok(0)
    }
}
fn silent() -> (std::sync::mpsc::Sender<()>, Silent) {
    let (tx, rx) = std::sync::mpsc::channel();
    (tx, Silent(rx))
}

fn strs(xs: &[&str]) -> Vec<String> {
    xs.iter().map(|s| s.to_string()).collect()
}

/// 跑一遍 CLI 入口，收 (退出码, stdout, stderr)。交的 stdin 是现成的（内存里的字节 · EOF · 不写、也不该被读的那一种）
/// ⇒ 静默窗照兜底上限给：读线程哪怕在机器忙时晚起，现成的字节也在窗里到，不会被判成 `no_input`。
/// 判「开着不写 ⇒ `no_input`」的那一条用 [`run_cli_within`] 给短窗。
fn run_cli<R: std::io::Read + Send + 'static>(args: &[String], stdin: R) -> (i32, String, String) {
    run_cli_within(args, stdin, guard_core::wall::CEILING)
}

/// 同 [`run_cli`]，静默窗由调用方给。
fn run_cli_within<R: std::io::Read + Send + 'static>(
    args: &[String],
    stdin: R,
    quiet: std::time::Duration,
) -> (i32, String, String) {
    let mut out: Vec<u8> = Vec::new();
    let mut err: Vec<u8> = Vec::new();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let rc = rt.block_on(run_io(
        args,
        &Default::default(),
        &crate::platform::fs::Own::for_tests(),
        stdin,
        quiet,
        &mut out,
        &mut err,
    ));
    (
        rc,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

fn err_code(stderr: &str) -> String {
    serde_json::from_str::<serde_json::Value>(stderr.trim())
        .ok()
        .and_then(|v| v["code"].as_str().map(str::to_string))
        .unwrap_or_else(|| format!("<stderr 不是信封：{stderr:?}>"))
}

/// ★ argv 载荷口与 stdin **答得逐字一样**（退出码 · stdout · stderr 三样都比）。挑的是出成品的那几条与几条别族的。
/// 真记录文件上的那一趟（`history-read` 出成品行）在真二进制的 e2e 里（`tests/e2e/backend-cc-bus.sh` 的 [CLI2]）——
/// 进程内拿不到一棵沙箱里的会话记录树。
#[test]
fn the_argv_payload_answers_byte_for_byte_like_stdin() {
    let cases: &[(&str, serde_json::Value)] = &[
        (
            "history-read",
            serde_json::json!({"path": "/nonexistent/cli2nd/a.jsonl"}),
        ),
        ("history-read", serde_json::json!({})),
        (
            "history-facts",
            serde_json::json!({"path": "/nonexistent/cli2nd/a.jsonl"}),
        ),
        (
            "history-page",
            serde_json::json!({"path": "/nonexistent/cli2nd/a.jsonl", "from": 0}),
        ),
        ("files-stat", serde_json::json!({"path": "/"})),
    ];
    let mut saw_ok = false;
    for (cmd, payload) in cases {
        let flag = flag_of(cmd);
        assert!(
            spec_for(&flag).is_some(),
            "{flag} 不在 CLI 面上 —— 本条挑错了命令"
        );
        let text = payload.to_string();
        let by_stdin = run_cli(
            &strs(&[&flag]),
            std::io::Cursor::new(text.clone().into_bytes()),
        );
        let b64 = crate::wire::b64_encode(text.as_bytes());
        let (_hold, quiet) = silent();
        // stdin 开着不写：argv 那一形**不该去碰 stdin**（碰了就是挂住或 no_input）。
        let by_argv = run_cli(
            &strs(&[&flag, crate::wire::cli_words::ARGS_B64_FLAG, &b64]),
            quiet,
        );
        // 失败信封的复制详情首行是出错那一刻的时刻（两趟各自取钟）：抹掉它再逐字比。
        let unclocked = |(rc, out, err): (i32, String, String)| {
            let err = match serde_json::from_str::<serde_json::Value>(err.trim()) {
                Ok(mut v) if v["detail"].is_string() => {
                    v["detail"] = clockless(v["detail"].as_str().unwrap()).into();
                    v.to_string()
                }
                _ => err,
            };
            (rc, out, err)
        };
        assert_eq!(
            unclocked(by_argv),
            unclocked(by_stdin.clone()),
            "{flag} {text}：argv 载荷口与 stdin 答得不一样"
        );
        saw_ok |= by_stdin.0 == 0;
    }
    assert!(
        saw_ok,
        "一条成功的都没有 —— 只比了错误信封，证明不了成品那条路逐字一样"
    );
}

/// ★ 声明口 `--view`（同帧面信封的 `view`，同一处解）：认不出的格 · 点了这条命令不出的成品 · 写坏了 ⇒ `bad_args`，
/// 而且**在读入参之前**就拒（stdin 是空的也一样拒，不是等到命令自己说缺 `path`）。缺值 · 给两次同样是用法错。
#[test]
fn a_bad_view_on_the_cli_face_is_refused_before_the_command_runs() {
    let refuse = |args: &[&str]| {
        let (rc, out, err) = run_cli(&strs(args), std::io::empty());
        assert_eq!((rc, out.as_str()), (2, ""), "{args:?}：该回失败信封");
        err_code(&err)
    };
    let v = crate::wire::cli_words::VIEW_FLAG;
    for bad in [
        r#"{"omit":{"record":["blcoks"]}}"#,
        r#"{"omit":{"facts":["touchedFiles"]}}"#,
        r#"{"where":{}}"#,
        r#"{"omit""#,
        "!!!",
    ] {
        assert_eq!(refuse(&["--history-read", v, bad]), "bad_args", "{bad}");
    }
    // base64 的那一形与 JSON 原样同一处判
    let b64 = crate::wire::b64_encode(br#"{"omit":{"record":["blcoks"]}}"#);
    assert_eq!(refuse(&["--history-read", v, &b64]), "bad_args");
    assert_eq!(refuse(&["--history-read", v]), "bad_args");
    assert_eq!(refuse(&["--history-read", v, "{}", v, "{}"]), "bad_args");
    // 不出成品的命令带声明：拒
    assert_eq!(
        refuse(&["--ping", v, r#"{"omit":{"record":["id"]}}"#]),
        "bad_args"
    );
    // 认得的声明：照常走到命令自己（EOF ⇒ 空入参 ⇒ 命令说缺 path，也是 bad_args —— 换一条不收入参的看它真放行）
    let (rc, _, _) = run_cli(&strs(&["--ping", v, "{}"]), std::io::empty());
    assert_eq!(rc, 0, "空声明 ＝ 全量，该放行");
}

/// ★ stdin 开着、一直不写：**立即回码**，不挂住（缺入参就说缺入参）；EOF 那一形照旧当 `{}` 交给命令自己判。
#[test]
fn a_silent_open_stdin_answers_at_once_instead_of_hanging() {
    for extra in [&[][..], &[crate::wire::cli_words::STDIN_LINE_FLAG][..]] {
        let (_hold, quiet) = silent();
        let mut args = strs(&["--history-read"]);
        args.extend(strs(extra));
        // 在另一条线程里跑、本线程掐表：挂住时这条红在 10 s，不是把整趟测试拖死。
        let (tx, rx) = std::sync::mpsc::channel();
        let a = args.clone();
        std::thread::spawn(move || {
            let _ = tx.send(run_cli_within(
                &a,
                quiet,
                std::time::Duration::from_millis(300),
            ));
        });
        let (rc, out, err) = rx
            .recv_timeout(guard_core::wall::CEILING)
            .unwrap_or_else(|_| panic!("{args:?}：stdin 开着不写，10 s 还没回 —— 那是挂住"));
        assert_eq!((rc, out.as_str()), (2, ""), "{args:?}：该回失败信封");
        assert_eq!(err_code(&err), "no_input", "{args:?}：码不对：{err}");
    }
    // EOF：照旧当空入参，由命令自己说缺什么（不是 no_input）。
    let (rc, _, err) = run_cli(&strs(&["--history-read"]), std::io::empty());
    assert_eq!((rc, err_code(&err).as_str()), (2, "bad_args"));
}

/// ★ `--stdin-line` 与 `--text` 一样**认任意位置**（原先只认紧跟子命令那一格，别处 ⇒ 静默退回「读到 EOF」、挂住）。
#[test]
fn the_one_line_flag_counts_wherever_it_sits() {
    let line = b"{\"path\":\"/nonexistent/cli2nd/a.jsonl\"}\n".to_vec();
    let at_one = run_cli(
        &strs(&["--history-read", crate::wire::cli_words::STDIN_LINE_FLAG]),
        ThenPanic(Some(line.clone())),
    );
    let at_end = run_cli(
        &strs(&[
            "--history-read",
            "--some-later-option",
            crate::wire::cli_words::STDIN_LINE_FLAG,
        ]),
        ThenPanic(Some(line)),
    );
    // 信封的 detail 里带着出错那一刻（到秒）：两趟跨过整秒就不一样 —— 机器一忙就更容易跨。比之前先把那一格抹平，
    // 判的是两处答的是同一件事，不是两次调用落在同一秒里。
    let unclocked = |(rc, out, err): (i32, String, String)| {
        let err = match err.find("时刻：") {
            Some(a) => {
                let b = err[a..].find("\\n").map_or(err.len(), |b| a + b);
                format!("{}时刻：<抹平>{}", &err[..a], &err[b..])
            }
            None => err,
        };
        (rc, out, err)
    };
    assert_ne!(err_code(&at_one.2), "no_input");
    assert_eq!(
        unclocked(at_end),
        unclocked(at_one),
        "`--stdin-line` 不在第二格时答得不一样"
    );
}

/// ★ 两个口二选一；用法错一律 `bad_args`，坏载荷 `bad_request`，超大 `args_too_large` —— 都是立即回、不截断。
#[test]
fn the_argv_payload_refuses_clearly() {
    let ok = crate::wire::b64_encode(b"{}");
    let refuse = |args: &[&str]| {
        let (_hold, quiet) = silent();
        let (rc, out, err) = run_cli(&strs(args), quiet);
        assert_eq!((rc, out.as_str()), (2, ""), "{args:?} 该被拒");
        err_code(&err)
    };
    // 两个都给。
    assert_eq!(
        refuse(&[
            "--history-read",
            crate::wire::cli_words::ARGS_B64_FLAG,
            &ok,
            crate::wire::cli_words::STDIN_LINE_FLAG
        ]),
        "bad_args"
    );
    assert_eq!(
        refuse(&[
            "--history-read",
            crate::wire::cli_words::STDIN_LINE_FLAG,
            crate::wire::cli_words::ARGS_B64_FLAG,
            &ok
        ]),
        "bad_args"
    );
    // 给了两次 · 缺值。
    assert_eq!(
        refuse(&[
            "--history-read",
            crate::wire::cli_words::ARGS_B64_FLAG,
            &ok,
            crate::wire::cli_words::ARGS_B64_FLAG,
            &ok
        ]),
        "bad_args"
    );
    assert_eq!(
        refuse(&["--history-read", crate::wire::cli_words::ARGS_B64_FLAG]),
        "bad_args"
    );
    // 不收入参的命令带它：用法错，不悄悄忽略（同 `--text`）。
    assert_eq!(
        refuse(&["--ping", crate::wire::cli_words::ARGS_B64_FLAG, &ok]),
        "bad_args"
    );
    // 坏 base64 · 解出来不是 UTF-8 · 不是 JSON。
    assert_eq!(
        refuse(&[
            "--history-read",
            crate::wire::cli_words::ARGS_B64_FLAG,
            "e30"
        ]),
        "bad_request"
    );
    let not_utf8 = crate::wire::b64_encode(&[0xff, 0xfe]);
    assert_eq!(
        refuse(&[
            "--history-read",
            crate::wire::cli_words::ARGS_B64_FLAG,
            &not_utf8
        ]),
        "bad_request"
    );
    let not_json = crate::wire::b64_encode(b"{nope");
    assert_eq!(
        refuse(&[
            "--history-read",
            crate::wire::cli_words::ARGS_B64_FLAG,
            &not_json
        ]),
        "bad_request"
    );
    // 超大：argv 那一形自己的上限（比系统单个参数的上限小一点，系统放得进来的才轮得到它说）。
    let big = "A".repeat(MAX_ARGS_B64_LEN.as_len() + 4);
    assert_eq!(
        refuse(&[
            "--history-read",
            crate::wire::cli_words::ARGS_B64_FLAG,
            &big
        ]),
        "args_too_large"
    );
    let just = crate::wire::b64_encode(&vec![b' '; MAX_ARGS_B64_LEN.as_len() / 4 * 3]);
    assert!(just.len() <= MAX_ARGS_B64_LEN.as_len());
    assert_ne!(
        refuse(&[
            "--history-read",
            crate::wire::cli_words::ARGS_B64_FLAG,
            &just
        ]),
        "args_too_large",
        "刚好到上限的不该被拒成太大"
    );
    // stdin 那一形超大：同一个码。
    let (rc, _, err) = run_cli(
        &strs(&["--history-read"]),
        std::io::Cursor::new(vec![b' '; MAX_CLI_STDIN.as_len() + 1]),
    );
    assert_eq!((rc, err_code(&err).as_str()), (2, "args_too_large"));
}

/// argv 那一形的上限**留在系统单个参数的上限之内**：Linux `MAX_ARG_STRLEN` ＝ 32 页 ＝ 131072 字节（含结尾 NUL），
/// 经 ssh 时整行命令是登录 shell `-c` 的**一个**参数 ⇒ 同一个上限管整行。比它大，本后端根本起不来、轮不到它回码。
#[test]
fn the_argv_cap_sits_inside_the_systems_single_argument_cap() {
    const LINUX_MAX_ARG_STRLEN: u64 = 32 * 4096;
    const {
        assert!(
            MAX_ARGS_B64_LEN.bytes < LINUX_MAX_ARG_STRLEN,
            "argv 载荷口的上限超过了系统单个参数的上限 —— 那一段永远轮不到本后端回码"
        )
    };
    assert_eq!(
        MAX_ARGS_B64_LEN.bytes % 4,
        0,
        "上限不是 4 的倍数 —— 刚好到上限的合法 base64 也会被拒"
    );
    const {
        assert!(
            MAX_ARGS_B64_LEN.bytes / 4 * 3 <= MAX_CLI_STDIN.bytes,
            "argv 口解出来的上限比 stdin 那一形还大"
        )
    };
}

/// ★ 协议文档写的数与代码里的常量是同一个（上限 · 静默窗 · 两个旗标 · 码）。改了常量不改文档，这里红。
#[test]
fn the_protocol_doc_states_the_input_limits_the_code_enforces() {
    let doc = include_str!("../../../src/doc/IPC-PROTOCOL.md");
    let sec = doc
        .split("## 8. CLI 一次性调用")
        .nth(1)
        .and_then(|s| s.split("\n## ").next())
        .expect("IPC-PROTOCOL.md 没有「8. CLI 一次性调用」那一节");
    let mib = MAX_CLI_STDIN.bytes / (1024 * 1024);
    assert_eq!(
        MAX_CLI_STDIN.bytes,
        mib * 1024 * 1024,
        "MAX_CLI_STDIN 不是整 MiB，下面这条比法要改"
    );
    for want in [
        crate::wire::cli_words::ARGS_B64_FLAG.to_string(),
        crate::wire::cli_words::STDIN_LINE_FLAG.to_string(),
        format!("{mib} MiB（{} 字节）", MAX_CLI_STDIN.bytes),
        format!("{} 字节", MAX_ARGS_B64_LEN.bytes),
        format!("{} ms", STDIN_QUIET.as_millis()),
        "`args_too_large`".to_string(),
        "`no_input`".to_string(),
        "任意位置".to_string(),
    ] {
        assert!(
            sec.contains(&want),
            "协议文档 §8 没写 {want:?}（代码里是这个数 / 这个词）"
        );
    }
}

/// 登记行上写了不上 CLI 面的那几条（`.stream_only(..)` · `.ui_only(..)`）与它那一句理由。
fn withheld_on_the_registry_line() -> impl Iterator<Item = &'static CommandSpec> {
    crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
        .filter(|s| s.cli != crate::wire::spec::Cli::Open)
}

/// ★ 不上 CLI 面的理由分三种、**互不重叠**：登记行上的 `.stream_only(..)`（一次性进程里结构上答不了：答出来是假话 / 活不过进程）·
/// `.ui_only(..)`（答得了，只是除了界面没人用得着 —— 这是关于调用方是谁的产品判断，第二个前端来了就该重看）· 测试里的 `NOT_ON_CLI`
/// （帧面硬臂与占了 ccm 的词）。混成一种时，后一种理由被读成前一种，第二个前端就够不着（审计 §4）。
#[test]
fn the_withheld_reasons_do_not_overlap_and_each_holds_its_own_kind() {
    use crate::wire::spec::Cli;
    let on_line: Vec<_> = withheld_on_the_registry_line().collect();
    assert!(
        on_line.len() >= 10,
        "登记行上写了不上 CLI 面的只有 {} 条 —— 本条在空转",
        on_line.len()
    );
    for spec in &on_line {
        let (name, cli) = (spec.name, &spec.cli);
        // 登记行上那两种收的都是**跑得起来**的命令（帧面硬臂那一种本来就跑不了，理由住 `NOT_ON_CLI`）。
        assert!(
            !spec.run.on_frame_arm(),
            "{name} 是帧面硬臂，理由该住 `NOT_ON_CLI`"
        );
        assert!(
            !NOT_ON_CLI.iter().any(|(n, _)| *n == name),
            "{name} 登记行上写了理由、`NOT_ON_CLI` 里又写了一条 —— 一条命令只有一种理由"
        );
        let (Cli::StreamOnly(why) | Cli::UiOnly(why)) = cli else {
            unreachable!("只收不上的那几条")
        };
        assert!(why.chars().count() >= 20, "{name} 的理由太短：{why:?}");
        // 「只有界面用得着」那一种，理由**不许**是「命令行那一侧直接敲 `ccm` 就是它」—— 那挡的是第二个入口，挡不住第二个前端。
        if matches!(cli, Cli::UiOnly(_)) {
            assert!(
                !why.contains("直接敲"),
                "{name} 的 `.ui_only` 理由是「直接敲 ccm」那一种 —— 那不是理由"
            );
        }
    }
    // `NOT_ON_CLI` 只收那两种。
    for (name, _) in NOT_ON_CLI {
        if let Some(spec) = crate::stream::inbound::registry::commands_in(
            crate::stream::inbound::registry::FEATURES,
        )
        .find(|x| x.name == *name)
        {
            assert!(
                spec.run.on_frame_arm() || crate::ccm_line::argv::is_ccm_word(&flag_of(name)),
                "`NOT_ON_CLI` 里的 {name} 跑得起来、也不是 ccm 的词 —— 它的理由该写在登记行上（`.stream_only` 或 `.ui_only`）"
            );
        }
    }
}

/// ★ 开窗只经常驻：命令行面上没有 `--quota-warm`（quota-warm 脚本走 `--resident-call`）。
#[test]
fn quota_warm_is_not_on_the_cli() {
    assert!(
        spec_for("--quota-warm").is_none(),
        "--quota-warm 还在 CLI 面上"
    );
    assert!(!handles("--quota-warm"));
}

/// ★ 只收本端的命令（登记行 `.local_only()`：写这一端独有那几份 ④）不上 CLI 面：别的后端经 ssh 跑 `ccm -- --<命令>` 与本机人敲的
/// 分不出谁在敲 ⇒ 一条都不是子命令，敲了回 `not_available_in_cli`、退 2，一个字节不写。
#[test]
fn local_only_commands_are_not_on_the_cli() {
    let local_only: Vec<&str> =
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
            .filter(|s| s.local_only)
            .map(|s| s.name)
            .collect();
    assert!(local_only.contains(&"machines-set"), "{local_only:?}");
    for name in local_only {
        let flag = flag_of(name);
        assert!(!handles(&flag), "{flag} 还在 CLI 面上");
        assert!(!is_subcommand(&flag), "{flag} 还是子命令");
        let mut err: Vec<u8> = Vec::new();
        let rc = refuse_unknown_to(
            &[flag.clone(), "--args-b64".into(), "e30=".into()],
            &mut err,
            &crate::common::time::Tz::default(),
        );
        let err = String::from_utf8(err).unwrap();
        assert_eq!(
            (rc, err_code(&err)),
            (2, "not_available_in_cli".to_string()),
            "{flag}：{err}"
        );
    }
}

/// ★ 审计 §4 复核后放出的那几条（理由原是「只有界面用得着」，一次性进程里答得出真话）今天在 CLI 面上。
#[test]
fn the_commands_released_from_ui_only_are_on_the_cli() {
    for name in [
        "session-open-facts",
        "session-open-dir",
        "sessions-stop",
        "sessions-where",
        "terminal-ssh",
        "history-search-merge",
    ] {
        assert!(spec_for(&flag_of(name)).is_some(), "{name} 没上 CLI 面");
    }
}

/// CLI 面的失败信封就是交出去那一形（`cmd_wire::failed::Failed`）：stderr 那一行的格恰是 `code` · `said` · `detail`（没有按码定形的 `data` ⇒ 不出），
/// 那一句的格叫 `said`、不叫 `message`。
#[test]
fn the_cli_envelope_says_in_said() {
    let mut err: Vec<u8> = Vec::new();
    let rc = refuse_unknown_to(
        &["--no-such-flag".to_string()],
        &mut err,
        &crate::common::time::Tz::default(),
    );
    let line = String::from_utf8(err).unwrap();
    let v: serde_json::Value = serde_json::from_str(line.trim()).expect("一行 JSON");
    let keys: std::collections::BTreeSet<&str> = v
        .as_object()
        .expect("对象")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(rc, 2);
    assert_eq!(keys, ["code", "detail", "said"].into(), "{line}");
    assert!(v["said"].as_str().is_some_and(|s| !s.is_empty()), "{line}");
}

/// 失败信封只有一种（`{code, said, detail, data?}`）：调用方交来的下层原话（`Said.raw`）进复制详情的「原话」那一项，不上句子、不另立一格。
#[test]
fn the_raw_words_go_into_the_detail_not_a_field_of_their_own() {
    let f = failed_of(
        "resident-ensure",
        "spawn_failed",
        copy_core::said::Said::with_raw("那一句".to_string(), "Permission denied (os error 13)"),
    );
    let v = serde_json::to_value(&f).unwrap();
    assert_eq!(v["said"], "那一句", "{v}");
    assert!(v.get("raw").is_none(), "信封又多了一格 raw：{v}");
    let raw_label = copy_core::copy_text("detail.label.raw", &[]);
    assert!(
        f.detail
            .contains(&format!("{raw_label}：Permission denied (os error 13)")),
        "原话没进复制详情：{}",
        f.detail
    );
    let without = failed_of(
        "resident-ensure",
        "no_home",
        copy_core::said::Said::from("那一句".to_string()),
    );
    assert!(
        !without.detail.contains(&format!("{raw_label}：")),
        "没有原话也写了原话那一项：{}",
        without.detail
    );
}

/// 帧面跑一条命令，取它那一帧应答（JSON）。`within_ms` 照帧面信封那一格原样带。
fn frame_reply(cmd: &str, args: &serde_json::Value, within_ms: Option<u64>) -> serde_json::Value {
    let mut req = serde_json::json!({"id": "x", "cmd": cmd, "args": args});
    if let Some(ms) = within_ms {
        req["within_ms"] = ms.into();
    }
    let line = format!("{req}\n");
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    rt.block_on(async move {
        let (tx, mut rx) =
            tokio::sync::mpsc::channel(crate::stream::inbound::REPLY_CHANNEL_CAPACITY);
        crate::stream::inbound::spawn(
            std::io::Cursor::new(line.into_bytes()),
            tx,
            crate::stream::inbound::WatchDesk::new(|_| {
                tokio::sync::oneshot::channel::<Vec<crate::wire::WatchFrom>>().1
            }),
            crate::platform::fs::Own::for_tests(),
            false,
            crate::wire::HelloFlushed::for_tests(),
        )
        .await
        .unwrap();
        let mut got = None;
        while let Some(f) = rx.recv().await {
            let v = serde_json::to_value(&f).unwrap();
            if v["kind"] == "reply" && v["id"] == "x" {
                got = Some(v);
            }
        }
        got.expect("帧面没回应答")
    })
}

/// CLI 面跑同一条（入参走 argv 口），取 stderr 那一行信封。
fn cli_failure(cmd: &str, args: &serde_json::Value, extra: &[&str]) -> (i32, String) {
    let mut argv = vec![
        flag_of(cmd),
        crate::wire::cli_words::ARGS_B64_FLAG.to_string(),
        crate::wire::b64_encode(args.to_string().as_bytes()),
    ];
    argv.extend(extra.iter().map(|s| s.to_string()));
    let (rc, out, err) = run_cli(&argv, std::io::empty());
    assert!(out.is_empty(), "{cmd} 失败时 stdout 该是空的：{out}");
    (rc, err)
}

/// 复制详情首行是出错那一刻的时刻（两个面各自取钟）：比之前抹成同一个值，别的行逐字比。
fn clockless(detail: &str) -> String {
    let at = format!("{}：", copy_core::copy_text("detail.label.at", &[]));
    detail
        .lines()
        .map(|l| if l.starts_with(&at) { at.as_str() } else { l })
        .collect::<Vec<_>>()
        .join("\n")
}

/// 失败那一份里给人和程序读的四格（`detail` 抹掉时刻）。
fn failure_face(v: &serde_json::Value) -> serde_json::Value {
    serde_json::json!({
        "code": v["code"],
        "said": v["said"],
        "detail": v["detail"].as_str().map(clockless),
        "data": v.get("data").cloned().unwrap_or(serde_json::Value::Null),
    })
}

/// ★ **同一个失败，帧面与 CLI 面说的一字不差**：`code` · `said` · `detail`（复制详情）· `data` 出自同一份失败载体。
/// 挑的三形：有「码 → 句」表的（句子换成表里那句、处理器原话进详情）· 带系统原话的 · 普通的。
#[test]
fn a_failure_reads_the_same_on_the_frame_face_and_the_cli_face() {
    let base = std::env::temp_dir().join(format!("ccm-cliface-{}", std::process::id()));
    std::fs::create_dir_all(&base).unwrap();
    let file = base.join("f.txt");
    std::fs::write(&file, b"x").unwrap();
    let cases = [
        ("terminal-preview", serde_json::json!({})),
        (
            "files-ls",
            serde_json::json!({"path": file.to_str().unwrap()}),
        ),
        (
            "history-facts",
            serde_json::json!({"path": "/nonexistent/cliface/a.jsonl"}),
        ),
    ];
    for (cmd, args) in &cases {
        let frame = frame_reply(cmd, args, None);
        assert_eq!(frame["ok"], false, "{cmd} 在帧面没失败：{frame}");
        let (rc, err) = cli_failure(cmd, args, &[]);
        assert_eq!(rc, 2, "{cmd}：{err}");
        let cli: serde_json::Value = serde_json::from_str(err.trim())
            .unwrap_or_else(|e| panic!("{cmd} 的 stderr 不是一行 JSON（{e}）：{err:?}"));
        assert!(
            cli["detail"].as_str().is_some_and(|d| !d.trim().is_empty()),
            "{cmd} 的 CLI 信封没带复制详情：{cli}"
        );
        assert_eq!(
            failure_face(&cli),
            failure_face(&frame),
            "{cmd}：CLI 面与帧面对同一个失败说得不一样"
        );
    }
    std::fs::remove_dir_all(&base).ok();
}

/// CLI 入口自己拒的（用法错 · 入参坏）也带复制详情：「命令」那一项是这条子命令的名字，「码」那一项是那个码。
#[test]
fn a_refusal_at_the_cli_door_carries_a_detail_too() {
    let (rc, _out, err) = run_cli(&strs(&["--ping", "--args-b64", "e30="]), std::io::empty());
    assert_eq!(rc, 2);
    let v: serde_json::Value = serde_json::from_str(err.trim()).unwrap();
    assert_eq!(v["code"], "bad_args", "{v}");
    let detail = v["detail"]
        .as_str()
        .unwrap_or_else(|| panic!("没带 detail：{v}"));
    let label = |k: &str| copy_core::copy_text(k, &[]);
    assert!(
        detail.contains(&format!("{}：ping", label("detail.label.command"))),
        "{detail}"
    );
    assert!(
        detail.contains(&format!("{}：bad_args", label("detail.label.code"))),
        "{detail}"
    );
}

/// `--text`（给人看那一形）的失败：stderr 是那一句 ＋ 下面原样接复制详情（同界面［复制详情］复制出去的那一段），不是 JSON；退出码照旧 2。
#[test]
fn the_text_form_of_a_failure_is_the_sentence_over_its_detail() {
    let (rc, _out, err) = run_cli(
        &strs(&["--quota-read", "--args-b64", "e30="]),
        std::io::empty(),
    );
    let json: serde_json::Value = serde_json::from_str(err.trim()).unwrap();
    let (rc_t, out_t, err_t) = run_cli(
        &strs(&["--quota-read", "--text", "--args-b64", "e30="]),
        std::io::empty(),
    );
    assert_eq!((rc, rc_t), (2, 2));
    assert!(out_t.is_empty(), "{out_t}");
    assert!(
        serde_json::from_str::<serde_json::Value>(err_t.trim()).is_err(),
        "--text 的失败不该还是 JSON：{err_t}"
    );
    let (said, detail) = err_t
        .trim_end()
        .split_once('\n')
        .unwrap_or_else(|| panic!("没有详情那几行：{err_t:?}"));
    assert_eq!(said, json["said"].as_str().unwrap());
    assert_eq!(
        clockless(detail),
        clockless(json["detail"].as_str().unwrap())
    );
}

/// ★ CLI 面的 `--within-ms` 与帧面信封的 `within_ms` 同名同义：同一个期限、同一条命令，到点回的是同一份失败（码 · 句 · 详情）。
/// 1 ms 不够余量 ⇒ 总期限此刻就到 ⇒ 第一发子进程不起、直接回超时（两个面都不碰 tmux）。
#[test]
fn the_cli_deadline_times_out_exactly_like_the_frame_one() {
    let args = serde_json::json!({});
    let frame = frame_reply("terminals-list", &args, Some(1));
    assert_eq!(
        frame["code"],
        crate::platform::child::TIMED_OUT,
        "帧面没按期限超时：{frame}"
    );
    let (rc, err) = cli_failure(
        "terminals-list",
        &args,
        &[crate::wire::cli_words::WITHIN_MS_FLAG, "1"],
    );
    assert_eq!(rc, 2, "{err}");
    let cli: serde_json::Value = serde_json::from_str(err.trim())
        .unwrap_or_else(|e| panic!("stderr 不是一行 JSON（{e}）：{err:?}"));
    assert_eq!(failure_face(&cli), failure_face(&frame));
}

/// `--within-ms` 的用法：缺值 · 给两次 ⇒ `bad_args`（同 `--args-b64`）；值不是正整数 ⇒ 当没带（同帧面那一格的宽读），命令照常答。
#[test]
fn the_cli_deadline_option_refuses_like_the_other_options_and_reads_like_the_frame() {
    for argv in [
        vec!["--ping", crate::wire::cli_words::WITHIN_MS_FLAG],
        vec![
            "--ping",
            crate::wire::cli_words::WITHIN_MS_FLAG,
            "5000",
            crate::wire::cli_words::WITHIN_MS_FLAG,
            "5000",
        ],
    ] {
        let (rc, _out, err) = run_cli(&strs(&argv), std::io::empty());
        assert_eq!(
            (rc, err_code(&err)),
            (2, "bad_args".to_string()),
            "{argv:?}"
        );
    }
    for v in ["0", "-1", "1.5", "soon", "5000"] {
        let (rc, out, err) = run_cli(
            &strs(&["--ping", crate::wire::cli_words::WITHIN_MS_FLAG, v]),
            std::io::empty(),
        );
        assert_eq!(rc, 0, "{v}：{err}");
        assert!(!out.trim().is_empty(), "{v}");
    }
}

/// ★ 一次性调一条要入参的命令却什么都没给（例：`--history-page` 不带 stdin）：失败信封的那一句照旧是「请求格式不对」，
/// 复制详情里说出缺的是什么（哪一格 · 什么形状）—— 只记一行日志的话，信封里只有时刻 · 机器 · 命令 · 码，看的人不知道缺了什么。
#[test]
fn a_one_shot_without_its_args_says_what_is_missing_in_the_detail() {
    let (rc, _, err) = run_cli(&strs(&["--history-page"]), std::io::empty());
    assert_eq!(rc, 2);
    let v: serde_json::Value = serde_json::from_str(err.trim()).expect("stderr 一行 JSON");
    assert_eq!(v["code"], "bad_args");
    assert_eq!(
        v["said"],
        copy_core::copy_text("beContract.malformed.say", &[]),
        "那一句不带英文诊断"
    );
    let detail = v["detail"].as_str().unwrap();
    assert!(
        detail.contains("missing field `path`"),
        "详情没说缺什么：{detail}"
    );
    assert!(
        detail.contains("stdin") && detail.contains(crate::wire::cli_words::ARGS_B64_FLAG),
        "详情没说入参从哪给：{detail}"
    );
}

/// 声明口解不开（契约错，经 `contract::malformed_said`）：那一句只有「请求格式不对」，诊断进原话 ——
/// base64 解不开那一截的诊断原样跟进来，原话里不再套一句「请求格式不对」。
#[test]
fn a_view_that_does_not_decode_keeps_one_clean_diagnostic() {
    let say = copy_core::copy_text("beContract.malformed.say", &[]);
    let e = view_of(&["--view".to_string(), "@@@@".to_string()]).unwrap_err();
    assert_eq!(e.said, say);
    let raw = e.raw.unwrap_or_default();
    assert!(raw.contains("base64"), "诊断没进原话：{raw:?}");
    assert!(!raw.contains(&say), "原话里夹着另一句契约错：{raw:?}");
}

/// 流模式起参的声明解不开：交给起不成那一句的是诊断本身（复制详情里看得到哪里不对），不是又一句「请求格式不对」。
#[test]
fn a_stream_view_that_does_not_decode_hands_on_its_diagnostic() {
    let why = split_stream_flags(vec!["--view".to_string(), "@@@@".to_string()])
        .map(|_| ())
        .unwrap_err();
    assert!(guard_core::contains_word(&why, "base64"), "{why:?}");
    assert!(
        !why.contains(&copy_core::copy_text("beContract.malformed.say", &[])),
        "交下去的是那一句、不是诊断：{why:?}"
    );
}

/// ★ stdin 那一形喂的不是 JSON（`{nope`）：同 argv 那一形回 `bad_request`；那一句是契约坏了的那一句
/// （`beContract.malformed.say`），解码器那一句（`args JSON parse failed`）只进原话（复制详情里），不进那一句。
#[test]
fn a_stdin_line_that_is_not_json_is_a_bad_request_with_the_parser_in_the_raw() {
    let (rc, out, err) = run_cli(
        &strs(&["--history-read"]),
        std::io::Cursor::new(b"{nope".to_vec()),
    );
    assert_eq!((rc, out.as_str()), (2, ""), "{err}");
    let v: serde_json::Value = serde_json::from_str(err.trim())
        .unwrap_or_else(|e| panic!("stderr 不是一行 JSON（{e}）：{err:?}"));
    assert_eq!(v["code"], "bad_request", "{v}");
    assert_eq!(
        v["said"],
        copy_core::copy_text("beContract.malformed.say", &[]),
        "{v}"
    );
    assert!(
        !v["said"]
            .as_str()
            .unwrap_or_default()
            .contains("args JSON parse failed"),
        "解码器那一句不该进那一句：{v}"
    );
    assert!(
        v["detail"]
            .as_str()
            .is_some_and(|d| d.contains("args JSON parse failed")),
        "原话该在复制详情里：{v}"
    );
}

// ───────────────────────── 入参形 ─────────────────────────

/// ★ 入参一种形都对不上：`bad_args` 的原话列出每种入参形（整份入参是几种形之一 · 某一格是几种形之一），没有 serde 的 untagged 那一句。
#[test]
fn an_args_form_mismatch_lists_the_forms() {
    for (cmd, args, wants) in [
        (
            "history-facts",
            serde_json::json!({}),
            &["path: string", "sid: string"][..],
        ),
        (
            "rotation-view",
            // `{}` 对得上 `{ pool?: … }` 那一形（缺 ＝ `null`）：交一个不是对象的，三种形都对不上。
            serde_json::json!({"target": 5}),
            &[
                "`target`",
                "sid: string",
                "strategy: string",
                "pool: AgentKind | null",
            ][..],
        ),
    ] {
        let (rc, err) = cli_failure(cmd, &args, &[]);
        assert_eq!(rc, 2, "{cmd}：{err}");
        let v: serde_json::Value = serde_json::from_str(err.trim()).unwrap();
        assert_eq!(v["code"], "bad_args", "{cmd}：{err}");
        let detail = v["detail"].as_str().unwrap();
        assert!(
            !detail.contains("untagged"),
            "{cmd} 还是 untagged 那一句：{detail}"
        );
        for w in wants {
            assert!(detail.contains(w), "{cmd} 的原话没列 {w}：{detail}");
        }
    }
}

/// 入参形表照各条入参类型的 TS 声明现打：入参本身是几种对象形之一 ⇒ `at` 空；入参的某一格是 ⇒ `at` 是那一格。
/// 对象形里有字面量格（`kind: "x"`）或打头是带引号的键（`{ "set": … }`）的是带判别格 · 外层带名字的枚举，serde 报得出哪一种不认得，不进表。
fn arg_forms_fresh() -> String {
    use std::collections::BTreeMap;
    let mut table: BTreeMap<&str, Vec<serde_json::Value>> = BTreeMap::new();
    for s in
        crate::stream::inbound::registry::commands_in(crate::stream::inbound::registry::FEATURES)
            .filter(|s| s.takes_input && !s.run.on_frame_arm())
    {
        let shape = s.run.shape();
        let decls: BTreeMap<&str, String> = shape
            .decls
            .iter()
            .map(|(n, d)| (n.as_str(), ts_body(d)))
            .collect();
        let Some(req) = decls.get(shape.req.as_str()) else {
            continue;
        };
        let mut rows = Vec::new();
        if let Some(forms) = object_forms(req, &decls) {
            rows.push(serde_json::json!({"at": "", "enum": shape.req, "forms": forms}));
        } else if let Some(inner) = req.strip_prefix('{').and_then(|r| r.strip_suffix('}')) {
            for field in split_top(inner, ',') {
                let Some((name, ty)) = field.split_once(':') else {
                    continue;
                };
                let name = name.trim().trim_end_matches('?');
                let ty = ty.trim().trim_end_matches("| null").trim();
                let Some(body) = decls.get(ty) else {
                    continue;
                };
                if let Some(forms) = object_forms(body, &decls) {
                    rows.push(serde_json::json!({"at": name, "enum": ty, "forms": forms}));
                }
            }
        }
        if !rows.is_empty() {
            table.insert(s.name, rows);
        }
    }
    let mut out = String::from("{\n");
    let n = table.len();
    for (i, (cmd, rows)) in table.iter().enumerate() {
        let comma = if i + 1 < n { "," } else { "" };
        out.push_str(&format!(
            "  {}: {}{comma}\n",
            serde_json::Value::from(*cmd),
            serde_json::Value::from(rows.clone())
        ));
    }
    out.push('}');
    out
}

/// TS 声明 `type X = …;` ⇒ `…`：去掉注释、空白压成一个、`, }` 收成 ` }`。
fn ts_body(decl: &str) -> String {
    let mut s = String::new();
    let mut rest = decl;
    while let Some(i) = rest.find("/*") {
        s.push_str(&rest[..i]);
        rest = rest[i..].find("*/").map_or("", |j| &rest[i + j + 2..]);
    }
    s.push_str(rest);
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let s = s.replace(", }", " }").replace("{ }", "{}");
    let s = s.trim_end_matches(';').trim();
    s.split_once(" = ").map_or(s, |(_, b)| b).trim().to_string()
}

/// 按最外层的 `sep` 切（括号里的不切）。
fn split_top(s: &str, sep: char) -> Vec<String> {
    let (mut out, mut cur, mut depth) = (Vec::new(), String::new(), 0i32);
    for c in s.chars() {
        match c {
            '{' | '(' | '[' | '<' => depth += 1,
            '}' | ')' | ']' | '>' => depth -= 1,
            _ => {}
        }
        if c == sep && depth == 0 {
            out.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

/// 一段类型是不是「几种对象形之一」（两种以上、每种都是对象、没有字面量格）⇒ 各种形（具名的换成它的声明）。
fn object_forms(
    body: &str,
    decls: &std::collections::BTreeMap<&str, String>,
) -> Option<Vec<String>> {
    let members = split_top(body, '|');
    if members.len() < 2 {
        return None;
    }
    members
        .iter()
        .map(|m| {
            let m = decls.get(m.as_str()).map_or(m.as_str(), String::as_str);
            (m.starts_with('{')
                && m.ends_with('}')
                && !m.contains(": \"")
                && !m.starts_with("{ \""))
            .then(|| m.to_string())
        })
        .collect()
}

/// ★ 入参形表（`cli.rs` 的 `ARG_FORMS`）与照类型现打的逐字相等；表里至少有 `history-facts` 与 `rotation-view` 那两处。
#[test]
fn the_arg_forms_table_is_what_the_types_generate() {
    let fresh = arg_forms_fresh();
    assert!(
        fresh.contains("\"history-facts\"") && fresh.contains("\"rotation-view\""),
        "现打的表里没有 history-facts · rotation-view —— 生成器在空转：\n{fresh}"
    );
    assert_eq!(
        ARG_FORMS, fresh,
        "`cli.rs` 的 ARG_FORMS 与照类型现打的不一致：把下面这一段照抄进 `ARG_FORMS = r#\"…\"#`\n{fresh}"
    );
}

// ───────────────────────── --text 拼不出 ─────────────────────────

/// ★ `--text`：有可拼的 ⇒ 拼出来的字；没有、档只读 ⇒ `no_text`；没有、档不是只读（做成了）⇒ 那一行 JSON。
#[test]
fn text_or_json_joins_refuses_or_falls_back_by_the_tier() {
    use crate::wire::spec::Write;
    let with = serde_json::json!({"text": "两条在跑"});
    assert_eq!(text_or_json(&with, Some(Write::Read)).unwrap(), "两条在跑");
    let bare = serde_json::json!({"n": 3});
    let f = text_or_json(&bare, Some(Write::Read)).unwrap_err();
    assert_eq!(f.code.as_deref(), Some("no_text"));
    assert!(
        f.raw.as_deref().unwrap_or_default().contains("--text"),
        "原话没说去掉 --text：{:?}",
        f.raw
    );
    for w in [
        Write::Target,
        Write::Action,
        Write::Cas("ifRev"),
        Write::Keyed("key"),
    ] {
        assert_eq!(
            text_or_json(&bare, Some(w)).unwrap(),
            bare.to_string(),
            "{w:?}"
        );
    }
}

/// ★ CLI 入口上：只读、回包空的那一条（`--ping`）带 `--text` ⇒ 退 2、stdout 空，stderr 是那一句 ＋ 复制详情（码 `no_text`）。
#[test]
fn a_text_ask_with_nothing_to_join_says_no_text() {
    let (rc, out, err) = run_cli(&strs(&["--ping", "--text"]), std::io::empty());
    assert_eq!(rc, 2, "stdout：{out:?} · stderr：{err}");
    assert!(out.is_empty(), "出了空行：{out:?}");
    assert!(err.contains("no_text"), "{err}");
    assert!(err.contains("--text"), "原话没说去掉 --text：{err}");
}

// ───────────────────────── --commands 的档与筛选 ─────────────────────────

/// 跑一遍 `--commands`（后面跟 `extra`），收 (退出码, stdout, stderr)。
fn commands(extra: &[&str]) -> (i32, String, String) {
    let args: Vec<String> = std::iter::once("--commands")
        .chain(extra.iter().copied())
        .map(str::to_string)
        .collect();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let rc = crate::stream::catalog::run_with(&args, &mut out, &mut err, &Default::default());
    (
        rc,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

/// `--commands` 带筛选那一趟交回的行（stdout 那一行里的 `commands`）。
fn listed(extra: &[&str]) -> Vec<serde_json::Value> {
    let (rc, out, err) = commands(extra);
    assert_eq!(rc, 0, "{extra:?} 没退 0：{err}");
    let v: serde_json::Value = serde_json::from_str(out.trim()).unwrap();
    v["commands"].as_array().unwrap().clone()
}

/// ★ 帧命令每条带档 `tier`（照登记行的档）与功能名 `feature`（登它的那个功能）；一次性子命令没有档、不带 `tier`。
#[test]
fn every_frame_row_carries_its_registry_tier_and_feature() {
    let rows = listed(&[]);
    let mut seen = 0;
    for f in crate::stream::inbound::registry::on() {
        for s in f.commands {
            let row = rows
                .iter()
                .find(|r| r["cmd"] == s.name)
                .unwrap_or_else(|| panic!("口里没有 {}", s.name));
            let tier = s.write.map(crate::stream::catalog::tier_word);
            assert_eq!(row["tier"].as_str(), tier, "{} 的档", s.name);
            assert_eq!(row["feature"], f.name, "{} 的功能", s.name);
            seen += 1;
        }
    }
    assert!(seen >= 50, "帧命令不足 50 条 —— 本断言在空转");
    let words: std::collections::BTreeSet<&str> =
        rows.iter().filter_map(|r| r["tier"].as_str()).collect();
    assert_eq!(
        words,
        ["action", "cas", "keyed", "read", "target"].into(),
        "五档要都出现、不多不少"
    );
    for r in rows.iter().filter(|r| r.get("cmd").is_none()) {
        assert!(r.get("tier").is_none(), "一次性子命令不带档：{r}");
    }
    let own = rows.iter().find(|r| r["cli"] == "--commands").unwrap();
    assert!(
        own.get("feature").is_none(),
        "不归功能的不带 feature：{own}"
    );
}

/// ★ 三种筛选各只留该留的，叠起来是「且」；不带筛选 ⇒ 全部。
#[test]
fn the_commands_filters_keep_only_their_rows() {
    let all = listed(&[]);
    assert_eq!(all.len(), crate::stream::catalog::catalog().len());

    // 一次性子命令那几行线上不带 `feature`：归哪个功能照口里的那一格（`home`）算。
    let sessions = listed(&["--feature", "sessions"]);
    let want: Vec<serde_json::Value> = crate::stream::catalog::catalog()
        .iter()
        .filter(|e| e.home == Some("sessions"))
        .map(|e| serde_json::to_value(e).unwrap())
        .collect();
    assert!(want.len() >= 10, "sessions 不足 10 条 —— 本断言在空转");
    assert!(
        want.iter().any(|r| r.get("cmd").is_none()),
        "sessions 登的一次性子命令一条都没有 —— 「也留一次性子命令」那一半在空转"
    );
    assert_eq!(sessions, want, "--feature sessions");

    let reads = listed(&["--reads"]);
    assert!(!reads.is_empty() && reads.len() < all.len(), "--reads 没筛");
    assert!(
        reads.iter().all(|r| r["tier"] == "read"),
        "--reads 漏进了别的档"
    );
    assert_eq!(
        reads.len(),
        all.iter().filter(|r| r["tier"] == "read").count(),
        "--reads 少了只读的"
    );

    // `--agent` 照登记处的去处表：表里有的 ⇒ 归某份 agent skill 才列；插件绑进来、表里没有的 ⇒ 不是 `.ui_only` 才列。
    use crate::stream::inbound::registry::{audience_of, for_agent};
    let agent = listed(&["--agent"]);
    let frame = || {
        crate::stream::inbound::registry::on()
            .iter()
            .flat_map(|f| f.commands)
    };
    let ui_only =
        |s: &crate::wire::spec::CommandSpec| matches!(s.cli, crate::wire::spec::Cli::UiOnly(_));
    let not_for_agent: std::collections::BTreeSet<&str> = frame()
        .filter(|s| match audience_of(s.name) {
            Some(_) => !for_agent(s.name),
            None => ui_only(s),
        })
        .map(|s| s.name)
        .collect();
    assert!(
        frame().any(|s| not_for_agent.contains(s.name) && !ui_only(s)),
        "不进 skill 的命令都带着 `.ui_only` —— 「照去处表、不照 `.ui_only`」那一半在空转"
    );
    for r in &agent {
        let cmd = r["cmd"].as_str().unwrap_or_default();
        assert!(
            !not_for_agent.contains(cmd),
            "--agent 里有不归 agent skill 的 {cmd}"
        );
    }
    assert_eq!(
        agent.len(),
        all.len() - not_for_agent.len(),
        "--agent 少了别的"
    );
    assert!(
        agent.iter().any(|r| r["cli"] == "--commands"),
        "一次性子命令 --agent 也列"
    );

    let both = listed(&["--reads", "--feature", "sessions", "--agent"]);
    let want: Vec<&serde_json::Value> = all
        .iter()
        .filter(|r| {
            r["feature"] == "sessions"
                && r["tier"] == "read"
                && !not_for_agent.contains(r["cmd"].as_str().unwrap_or_default())
        })
        .collect();
    assert!(!want.is_empty(), "叠起来一条都不剩 —— 本断言在空转");
    assert_eq!(both.iter().collect::<Vec<_>>(), want, "叠起来不是「且」");
}

/// 筛选写错 ⇒ `bad_args`、stdout 不出东西、退 2；原话说认得哪几个（功能名认不出 ⇒ 列出认得的功能 · 不认得的词 ⇒ 列出认得的筛选）。
#[test]
fn a_bad_commands_filter_is_refused_with_what_it_takes() {
    for (extra, needle) in [
        (&["--feature", "no-such"][..], "sessions"),
        (&["--feature"][..], "--feature"),
        (&["--feature", "sessions", "--feature", "bus"][..], "twice"),
        (&["--read"][..], "--reads"),
    ] {
        let (rc, out, err) = commands(extra);
        assert_eq!(rc, 2, "{extra:?}");
        assert!(out.is_empty(), "{extra:?} 出了 stdout：{out}");
        let v: serde_json::Value = serde_json::from_str(err.trim()).unwrap();
        assert_eq!(v["code"], "bad_args", "{extra:?}：{err}");
        assert!(
            v["detail"].as_str().unwrap().contains(needle),
            "{extra:?} 的原话没说 {needle}：{err}"
        );
    }
}

// ───────────────────────── --view 的具名预设 ─────────────────────────

/// ★ `--view agent`（一个小写词）⇒ 具名预设那一形（字符串）交给登记处那一处判；照它裁的成品少了预设挑掉的格。
/// 进程内没有一棵沙箱里的记录树，带成品的命令跑不出成功那一份：裁这一步照 CLI 入口同一条路（`view_of` → `plan_for` → `Plan::apply`）走。
#[test]
fn the_cli_view_flag_takes_a_named_preset() {
    let decl = view_of(&strs(&["--view", "agent"])).expect("--view agent 解得出");
    assert_eq!(decl, serde_json::json!("agent"));
    let plan = crate::stream::inbound::views::plan_for("history-read", &decl)
        .expect("history-read 收预设");
    let row = serde_json::json!({"rows": [{"end": 9, "record": {
        "t": "said", "id": "u1", "agent": "claude", "human": true, "draw": "card",
        "who": {"speaker": "human", "text": "x"}, "blocks": [{"type": "text", "text": "x"}],
    }}], "next": 9, "eof": true});
    let cut = plan.apply(Some(row.clone())).unwrap();
    assert!(
        row["rows"][0]["record"].get("draw").is_some()
            && cut["rows"][0]["record"].get("draw").is_none(),
        "预设没去掉 draw：{cut}"
    );
    assert_eq!(cut["rows"][0]["record"]["id"], "u1", "没挑掉的格照留");

    // CLI 入口上：预设过了声明那一关（错的是入参，不是 view）。
    let (rc, _, err) = run_cli(
        &strs(&["--history-read", "--view", "agent", "--args-b64", "e30="]),
        std::io::empty(),
    );
    assert_eq!(rc, 2);
    assert!(!err.contains("--view"), "预设在声明那一关就被拒了：{err}");
}

/// 认不出的预设名 ⇒ `bad_args`，原话说 `unknown preset`、列出认得的。
#[test]
fn an_unknown_view_preset_is_refused() {
    let (rc, out, err) = run_cli(
        &strs(&["--history-read", "--view", "nope", "--args-b64", "e30="]),
        std::io::empty(),
    );
    assert_eq!((rc, out.as_str()), (2, ""), "{err}");
    let v: serde_json::Value = serde_json::from_str(err.trim()).unwrap();
    assert_eq!(v["code"], "bad_args", "{err}");
    let detail = v["detail"].as_str().unwrap();
    assert!(
        detail.contains("unknown preset") && detail.contains("agent"),
        "{detail}"
    );
}
