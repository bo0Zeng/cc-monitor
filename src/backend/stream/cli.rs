//! 控制面的 CLI 入口：与 SSH 帧入口共用这台开着的命令（[`crate::stream::inbound::live`]）里同一个 `run`。给本机脚本与 skill 集成用。
//!
//! # 它不实现任何一条命令
//!
//! 把 `--<name>` 还原成 `<name>`，去开着的命令里查那条 `CommandSpec`，跑它自己的 `run` —— 两个入口在类型上落到同一个闭包。
//! 由此：后端 clippy 起进程那一组的放行点一处不增（本模块零 `Child::new`）；
//! `launch.rs` 那条「argv 直传，不过 shell」原样继承 —— CLI 面收 stdin JSON，不把参数摊进 argv。
//!
//! # §安全边界：理由与帧入口不是同一条
//!
//! 本入口的调用方是本机任意进程。理由是：本机进程本来就能直接跑 `tmux kill-session` / `tmux new-session`
//! （同一个 tmux server、同一个 `$TMUX_TMPDIR` 下的 socket，权限由文件系统把守）⇒ 本入口不新授任何权力。
//! 这条理由只覆盖「起 / 杀 tmux 会话」这一族；将来若有一条命令能做本机进程原本做不到的事，必须单独立一条理由。
//!
//! # 信封
//!
//! - 入：那条命令的 `args`（一段 JSON；空 = `{}`），两个口**二选一**，都是一处读（[`read_args`]，住 `cli_args`），每条子命令自动都有：
//!   - stdin：默认读到 EOF；带 [`crate::wire::cli_words::STDIN_LINE_FLAG`]（任意位置）⇒ 只读一行（给 stdin 关不掉的调用方：远端命令经 capture 那一跳交载荷，
//!     capture 不关远端 stdin）。stdin 开着却 [`crate::wire::cli_args::STDIN_QUIET`] 内一个字节都没来 ⇒ `no_input`，不挂住。
//!   - argv：[`crate::wire::cli_words::ARGS_B64_FLAG`] `<base64 的 JSON>`（任意位置；给写不了 stdin 的调用方：第二个前端的执行通道只有 stdout）。
//!     给了它就**不碰 stdin**；与 [`crate::wire::cli_words::STDIN_LINE_FLAG`] 一起给 ⇒ `bad_args`。
//!
//!   上限：stdin [`crate::wire::cli_args::MAX_CLI_STDIN`]；argv [`crate::wire::cli_args::MAX_ARGS_B64_LEN`]（编码后，留在系统单个参数的上限之内）。超了 `args_too_large`，不截断。
//! - 出：stdout 一行紧凑 JSON（命令没有返回值时是 `{}`），exit 0。例外是 [`crate::wire::cli_words::TEXT_FLAG`]（所有命令通用）：
//!   同一份回包里核心写好的那几格（顶上的 `text` · 每一处 `rows`）拼成给人看的字（`wire/ship_text.rs`，不按业务写）。
//! - 期限：[`crate::wire::cli_words::WITHIN_MS_FLAG`] `<毫秒>`（任意位置）与帧面请求信封的 `within_ms` 同名同义，到点回的是同一个码。
//! - 时区：[`crate::wire::cli_words::TZ_FLAG`] `<IANA 名>`（任意位置）与帧面请求信封的 `tz` 同名同义：回包里「几点」按看的那一台的钟写；没带 ⇒ 这一台的钟（[`crate::common::time::Tz::here`]）；缺值 · 认不得 ⇒ UTC。
//! - 错：exit 2 + stderr 一行 `{code, said, detail, data?}` —— 与帧面失败应答同一份（[`Failed`]）；带 [`crate::wire::cli_words::TEXT_FLAG`] ⇒ 那一句 ＋ 复制详情。
//! - exec 模型：1 exec = 1 请求 1 响应 1 退出，无 request-id。

use crate::common::contract;
use crate::common::said::Said;
use crate::wire::detail::Failed;
use crate::wire::spec::CommandSpec;
use crate::wire::spec::Settle as _;
use crate::wire::Request;
use copy_core::discard::{Discard, Why};
use std::io::{Read, Write};
use std::time::Duration;

/// 读入参（两个口 · 上限 · 静默窗 · 码）住 [`crate::wire::cli_args`]。
use crate::wire::cli_args::{bad_args, read_args, within_of, STDIN_QUIET};

/// 本入口回显给命令的 `id`。**帧面的 `id` 由客户端发号且不透明**，而一次性 exec
/// 天然 1:1、没有并发的第二条请求可混淆 ⇒ 这里给一个固定值，不假装有号段。
const CLI_REQUEST_ID: &str = "cli";

/// 一条命令**上不上 CLI 面** —— 从它那一行登记派生，不是手抄一张表。
///
/// 判据是帧面硬臂（`Typed::on_frame_arm`：登记行写 `How::Frame` / `How::FrameBlocking` 的那一档）：那种命令的实现住在 `inbound::dispatch` 的硬臂里，
/// 要 `replies` 通道与在飞表才能跑，而**一次性 exec 里两样都不存在**。
///
/// 另一条：派生出来的名字是 ccm 自己的诊断口（`--ccm-print` 这类）⇒ 不上。二进制叫 `ccm` 时
/// 按子命令集合分流（`control::sessions::launch::ccm::route`），占了 ccm 的词就把 `ccm --ccm-print` 抢进后端。
/// 第三条：登记行上写了 `.stream_only(..)`（一次性进程里结构上答不了）或 `.ui_only(..)`（答得了、只是除了界面没人用）⇒ 不上，
/// 理由就写在那一行（[`crate::wire::spec::Cli`]）。第四条：登记行上标了 `.local_only()`（写这一端独有那几份 ④）⇒ 不上：别的后端经 ssh 跑
/// `ccm -- --<命令>`（`remote_ask`）与本机人敲的走同一个 CLI 面、分不出谁在敲；敲了回 `not_available_in_cli`（[`refuse_unknown_to`]）。
pub(crate) fn cli_exposed(spec: &CommandSpec) -> bool {
    runs_once(spec) && !crate::ccm_line::argv::is_ccm_word(&flag_of(spec.name))
}

/// [`cli_exposed`] 除掉「是不是 ccm 的词」那一问：一次性进程里跑得了、也不是只给界面的、也不是只收本端的。
fn runs_once(spec: &CommandSpec) -> bool {
    !spec.run.on_frame_arm() && spec.cli == crate::wire::spec::Cli::Open && !spec.local_only
}

/// 手写的那几条一次性子命令（不从登记的帧命令派生的）：`stream::oneshot::all()` 那个全集。
fn cli_only(word: &str) -> bool {
    crate::stream::oneshot::oneshot(word).is_some()
}

/// 这个词是不是一条子命令（手写的那几条 ∪ 派生的 CLI 面）。闸门 [`is_query_mode`] 与分派认的都是它。
pub fn is_subcommand(word: &str) -> bool {
    cli_only(word) || handles(word)
}

/// 命令名 → CLI 子命令（`launch` → `--launch`）。
pub(crate) fn flag_of(name: &str) -> String {
    crate::wire::cli_words::cli_flag(name)
}

/// CLI 子命令 → 它在这台开着的命令（`inbound::live`）里的那条登记。
pub(crate) fn spec_for(flag: &str) -> Option<&'static CommandSpec> {
    crate::stream::inbound::live().find(|s| cli_exposed(s) && flag_of(s.name) == flag)
}

/// 这条命令要不要读 stdin：读 `spec.takes_input`（每条命令自己说，理由在 `CommandSpec::takes_input` 头注）。
/// 无条件读会让 `--ping` 这类探活口在一条不关的 stdin 上永远挂住；拿「有没有字段」代用也不对（`bus-list` 无输入、有输出字段）。
pub(crate) fn reads_stdin(spec: &CommandSpec) -> bool {
    spec.takes_input
}

/// 这个 flag 是不是一条只收本端的帧命令（不上 CLI 面，[`cli_exposed`] 第四条）。
fn local_only_spec(flag: &str) -> Option<&'static CommandSpec> {
    crate::stream::inbound::live().find(|s| s.local_only && flag_of(s.name) == flag)
}

/// 本入口认不认这个 flag。`main` 的分派臂只问它，**不写命令字面量** ——
/// 于是「帧面加一条命令」不需要回来改 `main`。
pub fn handles(flag: &str) -> bool {
    spec_for(flag).is_some()
}

/// 失败那一份投到 CLI 面（[`crate::wire::detail::emit_to`]：与别的 CLI 出口同一处）。
fn emit_failed(err: &mut dyn Write, f: &Failed, text: bool, tz: &crate::common::time::Tz) -> i32 {
    crate::wire::detail::emit_to(f, err, text, tz)
}

/// 一次性那一形里不认识的子命令（打头那一词不是任何一条子命令，或带着裸参数敲了一条删掉的）：
/// stderr 一行 `unknown_command` 失败信封（与别的 CLI 出口同一处出）、退出 2。
pub fn refuse_unknown(args: &[String], tz: &crate::common::time::Tz) -> i32 {
    refuse_unknown_to(args, &mut std::io::stderr(), tz)
}

/// [`refuse_unknown`] 的本体（stderr 是入参，测试喂替身）。`--text` 照收（那一句 ＋ 复制详情）。
pub(crate) fn refuse_unknown_to(
    args: &[String],
    err: &mut dyn Write,
    tz: &crate::common::time::Tz,
) -> i32 {
    let flag = args.first().map(String::as_str).unwrap_or_default();
    let text = args
        .iter()
        .skip(1)
        .any(|a| a == crate::wire::cli_words::TEXT_FLAG);
    // 只收本端的那几条是帧面命令、只是不上 CLI 面（[`cli_exposed`] 第四条）：照实说这条面上不跑，不说不认识。
    let local_only = local_only_spec(flag);
    let f = match local_only {
        Some(s) => contract::malformed_said(&format!(
            "{flag} only takes this end's own callers; the CLI face cannot tell who is typing"
        ))
        .coded("not_available_in_cli")
        .settle(s.name),
        None => crate::wire::detail::failed_said(
            None,
            cmd_wire::UNKNOWN_COMMAND,
            contract::malformed_said(&format!("unknown CLI flag {flag}")),
        ),
    };
    emit_failed(err, &f, text, tz)
}

/// 流模式起参的声明（`--stream --view <声明>`）认不出：不起流，stderr 一行失败信封（与别的 CLI 出口同一处出）、退出 2。
pub fn refuse_stream_view(why: Option<&str>, tz: &crate::common::time::Tz) -> i32 {
    let detail = why.unwrap_or_default().to_string();
    let f = contract::malformed_said(&format!("stream: {detail}")).coded("bad_args");
    emit_failed(&mut std::io::stderr(), &f.settle("stream"), false, tz)
}

/// CLI 控制面的一次性入口。返回进程退出码。
///
/// `tz` ＝ 看的那一台的时区（[`crate::wire::cli_words::TZ_FLAG`]，`main` 剥流旗标那一步剥出来的）：回包里「几点」按它写，同帧面信封的 `tz`。
/// `own` ＝ 启动入口造的那一份写句柄（只递给写自家状态的那几条，同帧面分派）。
pub async fn run(args: &[String], tz: &crate::common::time::Tz, own: &crate::platform::Own) -> i32 {
    // 一次性那一形没有看守：托管名单的家在这里装（`--terminals-list` 一次性问也列得出托管终端）。
    crate::host::managed::install(own);
    run_io(
        args,
        tz,
        own,
        std::io::stdin(),
        STDIN_QUIET,
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    )
    .await
}

/// [`run`] 的本体：stdin / stdout / stderr 是入参（测试喂替身，逐字比两个口的应答）。
pub(crate) async fn run_io<R: Read + Send + 'static>(
    args: &[String],
    tz: &crate::common::time::Tz,
    own: &crate::platform::Own,
    stdin: R,
    quiet: Duration,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32 {
    let flag = args.first().map(String::as_str).unwrap_or_default();
    let opts = &args[1..];
    // 「给人看」那一形：成功 ＝ 回包里写好的格拼成字（`wire/ship_text.rs`，不分命令）；失败那一形 ＝ 那一句 ＋ 复制详情。
    let text = opts.iter().any(|a| a == crate::wire::cli_words::TEXT_FLAG);
    let Some(spec) = spec_for(flag) else {
        // 走不到（`main` 只把已知 flag 派到这里），但**不许 panic**：与 `main` 那条 `_` 臂同一形。
        return refuse_unknown_to(args, err, tz);
    };
    let refuse = |err: &mut dyn Write, f: Said| emit_failed(err, &f.settle(spec.name), text, tz);
    let within_ms = match within_of(opts) {
        Ok(ms) => ms,
        Err(f) => return refuse(err, f),
    };
    // 出口的声明：与帧面同一处解、同一处拒（开跑之前）、同一处裁（成功的应答）。
    let (view, plan) = match view_of(opts)
        .and_then(|v| crate::stream::inbound::views::plan_for(spec.name, &v).map(|p| (v, p)))
    {
        Ok(vp) => vp,
        Err(f) => return refuse(err, f),
    };
    let mut input = String::new();
    if reads_stdin(spec) {
        match read_args(opts, stdin, quiet) {
            Ok(s) => input = s,
            Err(f) => return refuse(err, f),
        }
    } else if opts
        .iter()
        .any(|a| a == crate::wire::cli_words::ARGS_B64_FLAG)
    {
        // 不收入参的命令带 argv 载荷：用法错，不悄悄忽略（同 `--text`）。
        return refuse(
            err,
            contract::malformed_said(&format!("{flag} takes no args")).coded("bad_args"),
        );
    }
    let trimmed = input.trim();
    let cli_args: serde_json::Value = if trimmed.is_empty() {
        serde_json::json!({})
    } else {
        match serde_json::from_str(trimmed) {
            Ok(v) => v,
            Err(e) => {
                return refuse(
                    err,
                    contract::malformed_said(&format!("args JSON parse failed: {e}"))
                        .coded("bad_request"),
                )
            }
        }
    };
    let req = Request {
        id: CLI_REQUEST_ID.to_string(),
        cmd: spec.name.to_string(),
        args: cli_args,
        within_ms,
        // 声明已在上面解过、拒过（`plan`）；信封里照样带着，与帧面同形。
        view,
        tz: tz.clone(),
        // 与帧面同一处换算：发起方期限从收到起算、减余量换成截止时刻。
        until: crate::stream::inbound::until_of(within_ms),
        // CLI 面没有「看的那一端」那份称呼（命令行就在这台上）。
        ..Default::default()
    };
    // 总期限与帧面同一处装：登记了上限的（都在阻塞档）按上限与发起方期限里早的那个装；别的命令不装（`None`）。
    let total = crate::stream::inbound::install_total(&req);
    // 这几行是本模块的全部：派发落到那条登记自己的 `run`。
    let outcome: crate::wire::spec::Outcome =
        match crate::wire::spec::invoke(spec.run, &crate::stream::inbound::hands(Some(own))) {
            Some(crate::wire::spec::Prepared::Blocking(f)) => f(req),
            Some(crate::wire::spec::Prepared::Async(f)) => f(req).await,
            None => {
                return refuse(
                    err,
                    contract::malformed_said("this command is only served on the frame channel")
                        .coded("not_available_in_cli"),
                )
            }
        };
    drop(total);
    match outcome {
        Ok(a) => {
            let v = plan.apply(a.data).unwrap_or_else(|| serde_json::json!({}));
            // 成功的回包里也可能带复制详情（读不出那一形的 `detail`）：那一行时刻按 `--tz` 填。
            let line = if text {
                match text_or_json(&v, spec.write) {
                    Ok(l) => l,
                    Err(f) => return refuse(err, f),
                }
            } else {
                v.to_string()
            };
            let line = crate::common::time::fill_at(&line, tz);
            // CLI 面的应答写 stdout（JSON 那一形与 `--text` 那一形同一行）：写不进去 ⇒ 调用方已经走了（管道断），没有第二个地方可以说。
            // 回包带体（`files-read-chunk`）⇒ 照行协议写成带体的一帧（`resident_client::line`）；`--text` 只出那一句，不出体。
            match a.body.filter(|_| !text) {
                None => writeln!(out, "{line}"),
                Some(b) => out.write_all(&resident_client::line::frame_bytes(&line, Some(&b))),
            }
            .discard(Why::Diag);
            0
        }
        // 失败那一份与帧面同一处出（复制详情 · 按码定形的 `data`）。
        // 一个入参都没给就缺了格 ⇒ 原话里再说一句入参从哪给（一次性模式的入参只从这两处来）。
        Err(f) => {
            let f = with_forms(spec.name, f);
            let f =
                if f.code.as_deref() == Some("bad_args") && trimmed.is_empty() && reads_stdin(spec)
                {
                    let hint = format!(
                        "no args were given: pass a JSON object on stdin, or base64 of it after {}",
                        crate::wire::cli_words::ARGS_B64_FLAG
                    );
                    f.and_raw(Some(&hint))
                } else {
                    f
                };
            emit_failed(err, &f.settle(spec.name), text, tz)
        }
    }
}

/// `--text` 那一形的成功那一行：回包里有可拼的格（顶上的 `text` · 各处 `rows`）⇒ 拼出来的字（`wire/ship_text.rs`）；
/// 一样都没有 ⇒ 不出空行：档是只读的回 `no_text`（没做任何事，说清去掉 `--text` 拿 JSON）；档不是只读的已经做成了，不说失败，出那一行 JSON。
pub(crate) fn text_or_json(
    v: &serde_json::Value,
    tier: Option<crate::wire::spec::Write>,
) -> Result<String, Said> {
    let joined = crate::wire::ship_text::ship_text(v);
    if !joined.trim().is_empty() {
        return Ok(joined);
    }
    if tier == Some(crate::wire::spec::Write::Read) {
        return Err(contract::malformed_said(&format!(
            "this reply has no text cells (`text` · `rows`) to join; drop {} to get the JSON",
            crate::wire::cli_words::TEXT_FLAG
        ))
        .coded("no_text"));
    }
    Ok(v.to_string())
}

/// 入参形表：有的入参（或它的某一格）是几种对象形之一（serde 的 untagged 枚举），一种都对不上时 serde 只说
/// `data did not match any variant of untagged enum X`。表照命令名 ⇒ `[{at, enum, forms}]`（`at` 那一格，空 ＝ 整份入参）。
///
/// **生成物，勿手改**：判据照各条入参类型的 TS 声明现打、与这一段逐字比（`cli_tests.rs` 的
/// `the_arg_forms_table_is_what_the_types_generate`，红了它印出现打的那一段，照抄回来）。
pub(crate) const ARG_FORMS: &str = r#"{
  "history-facts": [{"at":"","enum":"HistoryFactsReq","forms":["{ path: string, limit?: number, after?: FactsAfter }","{ sid: string, limit?: number, after?: FactsAfter }"]}],
  "rotation-view": [{"at":"target","enum":"RotTarget","forms":["{ sid: string }","{ strategy: string }","{ pool: AgentKind | null }"]}]
}"#;

/// [`ARG_FORMS`] 的一行。
#[derive(Debug, serde::Deserialize)]
struct FormsAt {
    at: String,
    #[serde(rename = "enum")]
    name: String,
    forms: Vec<String>,
}

/// 入参一种形都对不上（原话是 serde 的 untagged 那一句）⇒ 原话换成「哪一格 · 各种入参形」；别的失败原样交回。
fn with_forms(cmd: &str, f: Said) -> Said {
    const UNTAGGED: &str = "untagged enum ";
    let Some(name) = f
        .raw
        .as_deref()
        .and_then(|r| r.split_once(UNTAGGED))
        .map(|(_, rest)| {
            rest.trim_start()
                .split(|c: char| !(c.is_alphanumeric() || c == '_'))
                .next()
                .unwrap_or_default()
                .to_string()
        })
    else {
        return f;
    };
    let table: std::collections::BTreeMap<String, Vec<FormsAt>> =
        serde_json::from_str(ARG_FORMS).unwrap_or_default();
    let Some(hit) = table
        .get(cmd)
        .and_then(|rows| rows.iter().find(|r| r.name == name))
    else {
        return f;
    };
    let forms = hit.forms.join(", ");
    let why = if hit.at.is_empty() {
        format!("args match none of their forms; they take one of: {forms}")
    } else {
        format!(
            "`{}` matches none of its forms; it takes one of: {forms}",
            hit.at
        )
    };
    bad_args(&why)
}

/// 声明口 [`crate::wire::cli_words::VIEW_FLAG`]（位置不限）⇒ 声明那一团（缺 ＝ `null` ＝ 全量）。值以 `{` 打头 ＝ JSON 原样；一个小写词 ＝ 具名预设（交字符串）；否则当 base64 解。
/// 缺值 · 给两次 · 解不出 ⇒ `bad_args`；声明本身认不认得由登记处那一处判（`stream/inbound/views.rs`，同帧面）。
pub(crate) fn view_of(opts: &[String]) -> Result<serde_json::Value, Said> {
    let flag = crate::wire::cli_words::VIEW_FLAG;
    let mut seen: Option<&str> = None;
    let mut i = 0;
    while i < opts.len() {
        if opts[i] == flag {
            let Some(v) = opts.get(i + 1).filter(|v| !v.starts_with("--")) else {
                return Err(bad_args(&format!("{flag} needs a value")));
            };
            if seen.replace(v.as_str()).is_some() {
                return Err(bad_args(&format!("{flag} given twice")));
            }
            i += 2;
            continue;
        }
        i += 1;
    }
    let Some(v) = seen else {
        return Ok(serde_json::Value::Null);
    };
    // 一个小写词 ⇒ 具名预设（`agent`）：交字符串，认不认得由登记处那一处判（`parse_view`）。
    if !v.is_empty() && v.bytes().all(|b| b.is_ascii_lowercase()) {
        return Ok(serde_json::Value::String(v.to_string()));
    }
    let text = if v.trim_start().starts_with('{') {
        v.to_string()
    } else {
        let bytes = crate::wire::b64_decode(v).map_err(|e| {
            bad_args(&format!(
                "{flag}: neither JSON nor base64 ({})",
                e.raw.unwrap_or_default()
            ))
        })?;
        String::from_utf8(bytes).map_err(|e| bad_args(&format!("{flag} is not UTF-8: {e}")))?
    };
    serde_json::from_str(&text).map_err(|e| bad_args(&format!("{flag}: not JSON ({e})")))
}

use crate::stream::inbound::views::{StreamView, StreamWants};

/// 从 argv 剥离流模式 flag，返回（剩余参数, 这条流要什么）。
///
/// **必须在一次性查询模式判定之前调用**（INVARIANT §26）。[`crate::wire::cli_words::TZ_FLAG`] 任意位置都剥（一次性 CLI 面同样按它写钟面；
/// 没写 ⇒ 这一台，见 [`StreamWants`]）；
/// [`crate::wire::cli_words::VIEW_FLAG`] 只在流模式那一形里剥（打头不是子命令；子命令的 `--view` 归它自己的 CLI 臂解）。
/// 声明解不出 · 认不出 ⇒ `Err(那几处)`（不起流）。
pub fn split_stream_flags(mut args: Vec<String>) -> Result<(Vec<String>, StreamWants), String> {
    args.retain(|a| !crate::wire::cli_words::STREAM_FLAGS.contains(&a.as_str()));
    let mut wants = StreamWants::default();
    if let Some(i) = args
        .iter()
        .position(|a| a == crate::wire::cli_words::TZ_FLAG)
    {
        let v = args.get(i + 1).filter(|v| !v.starts_with("--")).cloned();
        args.drain(i..i + 1 + usize::from(v.is_some()));
        wants.tz = crate::common::time::Tz::of(v.as_deref());
    }
    let subcommand = args.first().is_some_and(|a| is_subcommand(a));
    if !subcommand && args.iter().any(|a| a == crate::wire::cli_words::VIEW_FLAG) {
        // 解不开交诊断本身（原话）：起不成那一句由 `refuse_stream_view` 写。
        let decl = view_of(&args).map_err(|f| f.raw.unwrap_or(f.said))?;
        wants.view = StreamView::parse(&decl)?;
        let i = args
            .iter()
            .position(|a| a == crate::wire::cli_words::VIEW_FLAG)
            .unwrap_or_default();
        args.drain(i..(i + 2).min(args.len()));
    }
    Ok((args, wants))
}

/// 剥完流 flag 之后：这些参数该进查询模式，还是该进流模式？
///
/// 返回 `true` = 一次性查询。判据是 **`args[0]` 是不是一条已登记的子命令**，
/// 不再是「非空即查询」。
///
/// # 未知 `--flag` 忽略，未知**裸参数**仍报错
///
/// 两者要分开：
/// - 未知 `--flag`：可能是**新版 monitor 发给旧版 backend** 的。忽略它 + 一行 warn，
///   照常进流模式发 hello ⇒ monitor 拿得到握手、能看出对面旧、可以降级。
///   这条不能追溯修好**已经部署**的旧后端，但它让**下一个** flag 的新增是安全的。
/// - 未知裸参数（不以 `--` 开头）：那是明确的调用错误。任何未来协议都不会把裸参数放 `args[0]`，
///   静默吞掉只会让人查半天。**仍旧落进查询分支报 `unknown argument` + exit 2。**
pub fn is_query_mode(args: &[String]) -> bool {
    match args.first() {
        None => false,
        Some(first) => {
            // 只收本端的那几条不是子命令，但敲了是明确在要那条命令 ⇒ 进查询分支回 `not_available_in_cli`（不当未知旗标起流）。
            if is_subcommand(first) || local_only_spec(first).is_some() {
                return true;
            }
            // 不是子命令：这两种都算**明确的调用错误**，交给查询分支报 unknown argument + exit 2。
            //
            // - 还有任何一个**裸参数**（不以 `--` 开头）：任何未来协议都不会这么发。
            // - `args[0]` 是个**子命令选项**（如 `--scope`）：选项脱离了它的子命令，
            //   静默当成起流会让调用方拿到一堆 jsonl 行还以为查询成功了。
            if args.iter().any(|a| !a.starts_with("--"))
                || crate::wire::cli_words::SUBCOMMAND_OPTIONS.contains(&first.as_str())
            {
                return true;
            }
            for a in args {
                tracing::warn!(
                    "未知 flag {a}：本后端不认识它，已忽略并照常进流模式。\
                     （若这是新版 monitor 的新能力，请升级后端。）"
                );
            }
            false
        }
    }
}

#[cfg(test)]
#[path = "../../../tests/backend/stream/cli_tests.rs"]
pub(crate) mod tests;
