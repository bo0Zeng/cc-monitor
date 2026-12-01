//! **按墙钟判的上限只有一个数**：测试里「等多久算挂了」一律是 [`crate::wall::CEILING`]（300 秒）。
//!
//! 起因（10-11）：`scale6-memory-ledger.vitest.ts` 在负载 95（24 核）下撞上 vitest 默认的 5 秒、单跑就绿；
//! 截图台架在负载 20+ 下也随机漏了 8 张。按墙钟定的期限一紧，机器一忙判据就红，红了没人分得清是退步还是忙。
//! 规矩：判「够不够快」的改计步数 / 计调用次数 / 注入钟，真要看速度的进手跑的速度台（`tests/benches/`）；
//! 只为兜底「别挂死」的期限，一律用这一个数。量纲是「机器忙」，见 `wall` 模块头注。
//!
//! | # | 判什么 |
//! |---|---|
//! | W1 | 同一个数到处一样：Rust `wall::CEILING_SECS` · TS `tests/test-support/wall-ceiling.ts` 的 `WALL_CEILING_MS` · Kotlin 测试源里每一处 `WALL_CEILING_MS` · e2e `sandbox-env.sh` 的 `WALL_CEILING_S` · 截图台架 `tests/shots/run.mjs` 的 `WALL_CEILING_MS`；vitest 的 `testTimeout` / `hookTimeout` 就是它 |
//! | W2 | 门禁跑的测试源里，下面这几形的上限只许是那个数、也不许睡一会儿再断言（[`FORMS`]），例外逐条登记理由（[`EXEMPT`]，死行也红） |
//! | W3 | 用到 `WALL_CEILING_S` 的 e2e 脚本都 source 了 `sandbox-env.sh`（不然变量是空的，`timeout ""` 当场报错） |
//! | W4 | 每一形的认法在正反两个样本上判对（文件末尾） |
//!
//! 人群（门禁真跑的那些）：`tests/` 下 `*.vitest.ts` · `vitest.config.ts`；
//! `tests/` 下 `.rs` ＋ `src/` 下 `.rs` 的测试段（`test_source`）；手机端 `src/test` · `src/androidTest` · `testing/` 的 `.kt`；
//! `tests/e2e/` 下 `.sh`。不在人群里：`tests/evidence/`（量具与读数）· `tests/benches/`（速度台，手跑）·
//! 门禁不跑的 e2e 脚本 [`SH_NOT_GATED`] · 手跑的真机台架（`test_tiers` 的 `MANUAL_RIGS`）。
//!
//! 只抓**上限**：下限（`took >= 600ms`）与静窗（「这 400 毫秒里不许有事件」）机器忙只会让它更长 / 更弱，不会误红，不管。
//! 一秒以下的等待当轮询片或静窗（逐条看过：`recv_timeout(400ms)` 后面都是 `.is_err()` / `Timeout =>`）。
//!
//! 「睡一会儿再看」：不在轮询圈里的 `sleep(…)` 一律算（rs-sleep）·
//! e2e 里前台的 `sleep N` 不在轮询圈里（sh-sleep）· 拿圈数 × 睡眠当期限的 Rust 轮询圈（rs-poll，换成 `wall::rounds()`）。
//! 等一件事 ⇒ 等它成立；造时间差 ⇒ 直接写 mtime / 把钟拨给被测函数；看「没发生」⇒ 先等一个说明「定了」的正面迹象
//! （收尾记号、同一条输入口打进去的记号、终局应答），等不到这种迹象的静窗才登记进例外表。
//!
//! 买不到：
//! - TS 不在这里：测试源里 `setTimeout` / `setInterval` 只许 0，由 eslint 拦（`eslint.config.js`，基线 0 由 `eslint-baseline` 数着）；
//! - 期限藏进跨文件常量、`format!` 拼出来的，认不出（同文件里 `let` / `const` 绑的认得出）；藏进函数参数的只认 `…_ms` / `…_secs` 形参收整数字面量那一形（rs-ms-arg）；
//! - 被测系统自己的期限（喂给被测代码的 `deadline: …`、`connectTimeoutMs`）不是判据的期限，不在这几形里
//!   （喂给 `set_read_timeout` / `Instant::now() + …` 的算，那几处要么换成兜底的数、要么登记成「被测期限」）；
//! - e2e 里带秒数参数的自家等待函数（`wait_line … 12`）只认得出函数体里那一圈，调用处的数认不出 —— 今天几份都改成了不收秒数；
//! - 截图台架（`tests/shots/`）不在门禁里、不扫；只核 `run.mjs` 等页面起好的那个数是同一个（W1）。

use regex::Regex;
use std::collections::BTreeMap;
use std::path::Path;

/// 固定的正则只编一次（几千份文件 × 十几个式子，每次现编要几十秒）。
macro_rules! re {
    ($pat:expr) => {{
        static RE: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
        RE.get_or_init(|| Regex::new($pat).unwrap())
    }};
}

/// `tests/e2e/` 下门禁不跑的脚本（`e2e_gate_registry` 那张表登记过为什么）：不在人群里。
const SH_NOT_GATED: &[(&str, &str)] = &[
    (
        "tests/e2e/f40-suite.sh",
        "要 Xvfb 上真开着的窗口，手跑（`tests/e2e/README.md`）",
    ),
    ("tests/e2e/graylight-suite.sh", "同上：真窗口，手跑"),
    (
        "tests/e2e/local-backend-container/",
        "容器台架（要 docker 与一份装好的包），手跑",
    ),
];

/// 认得出的几形。`(名, 语言, 说明)`。
const FORMS: &[(&str, &str, &str)] = &[
    (
        "ts-timeout",
        "ts",
        "`timeout:` / `testTimeout:` / `hookTimeout:` 给了别的数",
    ),
    (
        "ts-trailing",
        "ts",
        "`it(…, () => {…}, 60_000)` 末尾那个期限参数",
    ),
    (
        "ts-waitfor",
        "ts",
        "`vi.waitFor` / `vi.waitUntil` 没给上限（默认 1 秒）或给了别的数",
    ),
    (
        "ts-upper",
        "ts",
        "量出来的耗时（`performance.now()` / `Date.now()` 之差）拿去比上界",
    ),
    (
        "rs-wait",
        "rs",
        "`recv_timeout` / `wait_timeout` / `Instant::now() + …` / `elapsed() < …` 的期限 ≥ 1 秒",
    ),
    (
        "rs-upper",
        "rs",
        "`assert!` 里量出来的耗时（`elapsed()` 或绑了它的名字）比上界",
    ),
    ("kt-test-timeout", "kt", "`@Test(timeout = …)`"),
    (
        "kt-withtimeout",
        "kt",
        "`runBlocking` 里的 `withTimeout(…)`（`runTest` 里的是虚拟时间，不算）",
    ),
    ("kt-waituntil", "kt", "Compose 的 `waitUntil`（默认 1 秒）"),
    (
        "kt-deadline",
        "kt",
        "`System.currentTimeMillis() + …` 自己搭的期限",
    ),
    ("sh-timeout", "sh", "`timeout <数>`"),
    (
        "sh-poll",
        "sh",
        "`for i in $(seq …)` / `for ((i=0; i<N; …))` ＋ `sleep`：拿圈数 × 睡眠当期限",
    ),
    (
        "rs-poll",
        "rs",
        "`for _ in 0..N { … break … sleep(…) }` / `(0..N).any(|_| … sleep(…))`：拿圈数 × 睡眠当期限（换成 `guard_core::wall::rounds()`）",
    ),
    (
        "rs-ms-arg",
        "rs",
        "期限藏进形参：函数拿形参 `…_ms` / `…_secs` 造 `Duration` 或比量出来的耗时，调用处给了 ≥ 1 秒的整数字面量（删除条件：全仓不再有这种形参）",
    ),
    (
        "rs-sleep",
        "rs",
        "不在轮询圈里的 `sleep(…)`：睡一会儿再看（等事件 ⇒ 等条件；造时间差 ⇒ 注入钟 / 直接写 mtime / 让后一件等前一件的信号）",
    ),
    (
        "sh-sleep",
        "sh",
        "前台的 `sleep N` 不在轮询圈里：睡一会儿再看（等事件 ⇒ `wall_until`）",
    ),
    (
        "sh-upper",
        "sh",
        "量出来的耗时（`date` / `EPOCHREALTIME` 之差）拿去比上界",
    ),
];

/// 例外：`(文件, 形, 那一行里的一段原文, 理由)`。每一行都得真的命中（死行 ⇒ 红）。
const EXEMPT: &[(&str, &str, &str, &str)] = &[
    (
        "tests/e2e/weak-net/build-image.sh",
        "sh-timeout",
        "timeout 2 bash -c",
        "建镜像前探本机代理口通不通（不通就不带代理建）：环境探测，不是判据",
    ),
    (
        "tests/e2e/tmux-target-acceptance.sh",
        "sh-timeout",
        "timeout 4 script -qec \"$TMUX_BIN -L $SOCK attach -t '=cc-p1:'\"",
        "接上之后 attach 不会自己退，4 秒是收它的采样窗；判的是「窗里没出现 can't find」，忙机只会让窗里更空、不会误红",
    ),
    (
        "tests/frontend/filewin/xvfb_rig.rs",
        "rs-poll",
        "let gone = (0..20).any(|_| {",
        "收尾的宽限：请子进程自己退、两秒不退就强杀 —— 不是判据，等多久不影响红绿；换成兜底的数反倒让每次收尾可能挂五分钟",
    ),
    (
        "tests/frontend/filewin/rows_tests.rs",
        "rs-poll",
        "for _ in 0..60 {",
        "实景那一趟里「真双击认不认得出那一行」那一维判不了、只印读数登记：`row_clicks` 可能一直是 0，只给它看一眼的窗；不判红绿",
    ),
    (
        "tests/backend/observe/one_wait_tests.rs",
        "rs-sleep",
        "std::thread::sleep(Duration::from_millis(",
        "写的那条线程晚一点才写，让被测的等先挂上：判的是「来了当场回」，等的上限是兜底的数；机器忙只让写更晚、等照样等到，不误红",
    ),
    (
        "tests/backend/runs_guard.rs",
        "rs-sleep",
        "std::thread::sleep(Duration::from_millis(300));",
        "同上：事件晚一点才来，判「没有期限就只被事件叫醒」；被测的等没有墙钟上限，机器忙不误红",
    ),
    (
        "tests/backend/observe/search_query_index_tests.rs",
        "rs-sleep",
        "std::thread::sleep(std::time::Duration::from_millis(2));",
        "打乱几件的完成先后：判的是结果仍按原序；睡不睡、睡多久只让乱序更可能，不影响红绿",
    ),
    (
        "tests/backend/relay/server_tests.rs",
        "rs-sleep",
        "std::thread::sleep(std::time::Duration::from_secs(5));",
        "假上游答完之后把连接多握一会儿（演「答了不关」的上游）：是夹具的行为，不是判据在等",
    ),
    (
        "tests/frontend/filewin/hover_sweep_tests.rs",
        "rs-sleep",
        "std::thread::sleep(std::time::Duration::from_secs(secs));",
        "真窗口台架量帧的窗长：开着窗口跑满这几秒再关，读数只印不判",
    ),
    (
        "tests/frontend/filewin/workspace_tests.rs",
        "rs-sleep",
        "std::thread::sleep(std::time::Duration::from_",
        "真窗口速度台的分段：每段跑满定长再记 CPU / 帧数读数，按键之间留拍；读数只印不判",
    ),
    (
        "tests/frontend/filewin/rows_tests.rs",
        "rs-sleep",
        "sleep(",
        "真窗口实景那一趟的 xdotool 节拍（移过去 · 点下去之间留拍，像人点）：那一维只印读数登记、不判红绿",
    ),
    (
        "tests/frontend/filewin/shell_keys_tests.rs",
        "rs-sleep",
        "sleep(",
        "同上：真窗口按键那一趟的 xdotool 节拍，两段打字之间要隔过「停一秒重来」那个窗",
    ),
    (
        "tests/backend/accounts/oauth/oauth_tests.rs",
        "rs-sleep",
        "std::thread::sleep(std::time::Duration::from_millis(300));",
        "假端点答第一发之前多握一会儿，让第二条线程先排到锁上：第二条晚到也照读第一发落下的那一份、不再发，断言照样成立；睡多久只让「排在锁上」那一形更可能撞上，不影响红绿",
    ),
    (
        "tests/backend/dial/remote_ask_tests.rs",
        "rs-upper",
        "*left <= 5_000",
        "`left` 是交给流的期限还剩多少、不是量出来的耗时：发起方给 5 秒，忙机只会让它剩得更少，上界恒成立，不误红",
    ),
    (
        "tests/backend/dial/remote_ask_tests.rs",
        "rs-wait",
        "given <= tokio::time::Instant::now() + std::time::Duration::from_millis(5_000),",
        "比的是算好的截止时刻与之后才取的「此刻 + 5 秒」：忙机只让右边更晚，不误红；不是在等什么",
    ),
    (
        "tests/backend/dial_egress_tests.rs",
        "rs-wait",
        "tokio::time::timeout(Duration::from_secs(1), tcp_hop(&ep, &direct))",
        "静窗：拨一个不回 SYN 的口，判这 1 秒里没有结局；忙机只让窗里更空，不误红",
    ),
    (
        "tests/backend/dial_egress_tests.rs",
        "rs-wait",
        "tokio::time::timeout(Duration::from_secs(5), tokio::task::spawn_blocking(|| ()))",
        "判唯一那条阻塞线程没被停在 SYN 上的连接占着：占着要到内核 SYN 超时（约 127 秒）才放，换成兜底的 300 秒就分不出来；5 秒对 127 秒，空活被忙机拖过 5 秒才会误红",
    ),
    (
        "tests/backend/egress/lib_tests.rs",
        "rs-wait",
        "tokio::time::timeout(Duration::from_secs(5), tokio::task::spawn_blocking(|| ()))",
        "判异步那一口丢掉之后唯一那条阻塞线程空着：被占要等到连接期限（这里给的 10 秒）才放，换成兜底的 300 秒就分不出来；5 秒对 10 秒，空活被忙机拖过 5 秒才会误红",
    ),
];

pub(super) const RS_CEILING: &str = "CEILING";
/// TS 那边认两个名字：数本身，与带着它的 `vi.waitFor` 选项（同一份文件里定义）。
const TS_CEILING: &[&str] = &["WALL_CEILING_MS", "UNTIL_CEILING"];
fn ts_ceiling(s: &str) -> bool {
    TS_CEILING.iter().any(|c| s.contains(c))
}
const KT_CEILING: &str = "WALL_CEILING_MS";
const SH_CEILING: &str = "WALL_CEILING_S";
const TS_CEILING_FILE: &str = "tests/test-support/wall-ceiling.ts";
const VITEST_CONFIG: &str = "vitest.config.ts";
const SH_ENV: &str = "tests/e2e/sandbox-env.sh";
const SHOTS_RUNNER: &str = "tests/shots/run.mjs";

// 认法里用到的语法记号（被扫的那几门语言的记号，不是要钉的事实）。
const C_BLOCK_OPEN: &str = "/*";
const TEST_ATTR: &str = "#[test]";
const TOKIO_TEST_ATTR: &str = "#[tokio::test";
const SH_PROC_SUBST: &str = "<(";
const SH_CMD_SUBST: &str = "$(";
/// 期限形参的命名习惯（rs-ms-arg）：`…_secs` · `…_ms`。
const SECS_SUFFIX: &str = "_secs";
const MS_SUFFIX: &str = "_ms";
/// 量出来的耗时常用的名字打头（`elapsed` · `waited` · `waited_ms` · `elapsed_secs` …）。
const MEASURED_STEMS: &[&str] = &["elapsed", "waited"];

/// `line` 里有一个以 `stem` 打头的词（前面不是标识符字符；后面接什么都行）。
fn starts_a_word(line: &str, stem: &str) -> bool {
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    line.match_indices(stem)
        .any(|(at, _)| !line[..at].chars().next_back().is_some_and(ident))
}

/// shell 读进另一份脚本的两种写法。
const SH_SOURCE_CMDS: &[&str] = &[". ", "source "];
/// shell 的行尾注释起头。
const SH_TRAILING_COMMENT: &str = " #";

/// 这一行（已剥整行注释）是不是 source 了 `sandbox-env.sh`：行首是 `.` / `source`，读的那一份是它。
fn sources_sandbox_env(line: &str) -> bool {
    let t = line.trim_start();
    SH_SOURCE_CMDS
        .iter()
        .filter_map(|c| t.strip_prefix(c))
        // 行尾注释不算：`. x.sh  # 见 sandbox-env.sh` 读的不是它。
        .any(|rest| {
            crate::contains_word(
                rest.split(SH_TRAILING_COMMENT).next().unwrap_or(""),
                "sandbox-env.sh",
            )
        })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Hit {
    pub form: &'static str,
    pub line: usize,
    pub text: String,
}

// ───────────────────────────── 人群 ─────────────────────────────

fn files() -> Vec<String> {
    let root = super::no_outside_refs::repo();
    // 跟踪的 ＋ 没跟踪又没忽略的读树况（`crate::listed_files`），不问 git
    let mut v: Vec<String> = crate::listed_files(&root)
        .into_iter()
        .filter(|r| root.join(r).is_file())
        .collect();
    v.sort();
    v.dedup();
    v
}

/// 本文件：认法自检的样本写在字符串里，不扫自己。
const SELF: &str = "tests/common/guard-core/wall_ceiling_tests.rs";

fn lang_of(rel: &str) -> Option<&'static str> {
    if rel == SELF {
        return None;
    }
    // 开发调度（`src/devsched` 与它的判据 `tests/devsched`）：独立工作区、按设计不链产品包，引不到 `guard_core::wall::CEILING`；
    // 它里面的兜底期限只一个常量，由它自己守。
    let out_of_gate = [
        "tests/evidence/",
        "tests/benches/",
        "src/devsched/",
        "tests/devsched/",
    ];
    if out_of_gate.iter().any(|p| rel.starts_with(p)) {
        return None;
    }
    if rel == VITEST_CONFIG || (rel.starts_with("tests/") && rel.ends_with(".vitest.ts")) {
        return Some("ts");
    }
    if rel.ends_with(".rs") && (rel.starts_with("tests/") || rel.starts_with("src/")) {
        return Some("rs");
    }
    if rel.starts_with("src/mobile/")
        && rel.ends_with(".kt")
        && (rel.contains("/src/test/")
            || rel.contains("/src/androidTest/")
            || rel.starts_with("src/mobile/testing/"))
    {
        return Some("kt");
    }
    if rel.starts_with("tests/e2e/")
        && rel.ends_with(".sh")
        && !SH_NOT_GATED.iter().any(|(p, _)| rel.starts_with(p))
        // 手跑的真机台架（`test_tiers` 那张表登记过为什么不进执行链）也不在人群里。
        && !super::test_tiers::MANUAL_RIGS.iter().any(|(p, _)| rel == *p)
    {
        return Some("sh");
    }
    None
}

fn read(rel: &str) -> String {
    let p = super::no_outside_refs::repo().join(rel);
    std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("读不到 {rel}：{e}"))
}

/// 一份文件里要扫的那段正文（注释剥掉；Rust · TS · Kotlin 行号不变）。Rust 的 `src/` 只取测试段。
fn body_of(rel: &str, lang: &str, raw: &str) -> String {
    match lang {
        "rs" => {
            let t = if rel.starts_with("src/") {
                crate::test_source(raw)
            } else {
                raw.to_string()
            };
            crate::strip_trailing_comments(&crate::strip_comment_lines(&t))
        }
        "ts" | "kt" => {
            crate::strip_trailing_comments(&crate::strip_comment_lines(&strip_c_blocks(raw)))
        }
        // 整行 `#` 注释删掉（行号往后会错位几行；例外表按原文认，不按行号）。
        "sh" => crate::strip_hash_comment_lines(raw),
        _ => unreachable!(),
    }
}

/// `/* … */` 块注释换成同样多的空行（行号不变）。TS / Kotlin 用。
fn strip_c_blocks(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut rest = src;
    while let Some(a) = rest.find(C_BLOCK_OPEN) {
        out.push_str(&rest[..a]);
        let Some(b) = rest[a..].find("*/") else {
            rest = "";
            break;
        };
        out.extend(rest[a..a + b + 2].chars().filter(|c| *c == '\n'));
        rest = &rest[a + b + 2..];
    }
    out.push_str(rest);
    out
}

// ───────────────────────────── 认法 ─────────────────────────────

fn line_at(src: &str, byte: usize) -> usize {
    src[..byte].matches('\n').count() + 1
}

fn line_text(src: &str, byte: usize) -> String {
    let a = src[..byte].rfind('\n').map_or(0, |i| i + 1);
    let b = src[byte..].find('\n').map_or(src.len(), |i| byte + i);
    src[a..b].trim().to_string()
}

/// 从 `open`（指着 `(`）起到配平的 `)` 为止那一段；不配平就取到文件尾。
fn paren_span(src: &str, open: usize) -> &str {
    let mut depth = 0i32;
    for (i, c) in src[open..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return &src[open..open + i + 1];
                }
            }
            _ => {}
        }
    }
    &src[open..]
}

fn num(s: &str) -> f64 {
    s.replace('_', "").parse().unwrap_or(0.0)
}

/// 一段 Rust 表达式里的 `Duration` 字面量（毫秒）。认不出 ⇒ None。
fn rs_literal_ms(expr: &str) -> Option<f64> {
    let re = re!(r"from_(secs_f64|secs_f32|secs|millis|micros|nanos)\(\s*([0-9][0-9_.]*)\s*\)");
    re.captures(expr).map(|c| {
        let n = num(&c[2]);
        match &c[1] {
            "millis" => n,
            "micros" => n / 1000.0,
            "nanos" => n / 1e6,
            _ => n * 1000.0,
        }
    })
}

/// 同一份文件里 `let` / `const` / `static` 绑了 `Duration` 字面量的名字（毫秒）。
fn rs_bound(src: &str) -> BTreeMap<String, f64> {
    let re = re!(
        r"(?:let|const|static)\s+(?:mut\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*(?::[^=;]*)?=\s*([^;]*)"
    );
    let mut m = BTreeMap::new();
    for c in re.captures_iter(src) {
        if &c[1] == "_" {
            continue;
        }
        if let Some(ms) = rs_literal_ms(&c[2]) {
            if !c[2].contains("Instant") {
                m.insert(c[1].to_string(), ms);
            }
        }
    }
    m
}

/// 期限表达式（一个调用的实参 / `+` 号右边）折成毫秒：字面量 · 绑过字面量的名字 · 它们乘一个整数。
fn rs_deadline_ms(expr: &str, bound: &BTreeMap<String, f64>) -> Option<f64> {
    let base = rs_literal_ms(expr).or_else(|| {
        let id = re!(r"[A-Za-z_][A-Za-z0-9_]*");
        let found = id
            .find_iter(expr)
            .find_map(|m| bound.get(m.as_str()).copied());
        found
    })?;
    let mul = re!(r"\*\s*([0-9][0-9_]*)");
    Some(mul.captures(expr).map_or(base, |c| base * num(&c[1])))
}

/// `(a, b, …)` 那一段里的第一个实参（顶层逗号之前）。
fn first_arg(span: &str) -> &str {
    let mut depth = 0i32;
    for (i, c) in span.char_indices() {
        match c {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 1 => return &span[..i],
            _ => {}
        }
    }
    span
}

/// `at` 所在那条测试走虚拟时间：`#[tokio::test(start_paused = true)]`，或测试体里调了 `tokio::time::pause()`。
/// 往回找最近的一个测试属性，往后看到下一个测试属性为止。
fn paused_tokio(src: &str, at: usize) -> bool {
    let head = &src[..at];
    let t = head.rfind(TEST_ATTR);
    let Some(k) = head.rfind(TOKIO_TEST_ATTR) else {
        return false;
    };
    if t.is_some_and(|t| t > k) {
        return false;
    }
    let end = src[at..]
        .find("#[test]")
        .into_iter()
        .chain(src[at..].find("#[tokio::test"))
        .min()
        .map_or(src.len(), |e| at + e);
    src[k..]
        .lines()
        .next()
        .is_some_and(|l| crate::contains_word(l, "start_paused"))
        || src[k..end].contains("time::pause()")
}

/// 从 `at` 起到语句末（`;`）那一段里有 `.is_err()`：等的是「这段时间里不许发生」（静窗），机器忙只会让它更弱。
fn quiet_window(src: &str, at: usize) -> bool {
    let end = src[at..].find(';').map_or(src.len(), |e| at + e);
    src[at..end].contains(".is_err()")
}

pub(super) fn rs_hits(src: &str) -> Vec<Hit> {
    let mut v = Vec::new();
    let bound = rs_bound(src);
    // rs-wait ①：等待调用的实参。
    let call = re!(
        r"\b(recv_timeout|wait_timeout|wait_timeout_ms|wait_timeout_while|time::timeout|set_read_timeout|set_write_timeout)\s*\("
    );
    for m in call.find_iter(src) {
        let arg = paren_span(src, m.end() - 1);
        // `time::timeout(d, fut)` 只看第一个实参（后面那个 future 里的数不是它的期限）。
        let arg = if m.as_str().starts_with("time::") {
            first_arg(arg)
        } else {
            arg
        };
        if paused_tokio(src, m.start()) || quiet_window(src, m.start()) {
            continue; // 虚拟时间 · 静窗
        }
        if !arg.contains(RS_CEILING) && rs_deadline_ms(arg, &bound).is_some_and(|ms| ms >= 1000.0) {
            v.push(Hit {
                form: "rs-wait",
                line: line_at(src, m.start()),
                text: line_text(src, m.start()),
            });
        }
    }
    // rs-wait ②：自己搭的期限 `Instant::now() + …` 与 `while t.elapsed() < …`。
    let plus = re!(r"Instant::now\(\)\s*\+\s*([^;{]*)");
    for c in plus.captures_iter(src) {
        let at = c.get(0).unwrap().start();
        if paused_tokio(src, at) {
            continue;
        }
        if !c[1].contains(RS_CEILING)
            && rs_deadline_ms(&c[1], &bound).is_some_and(|ms| ms >= 1000.0)
        {
            v.push(Hit {
                form: "rs-wait",
                line: line_at(src, at),
                text: line_text(src, at),
            });
        }
    }
    let lt = re!(r"\.elapsed\(\)(\.as_(secs|millis)\(\))?\s*<\s*([^{;]*)");
    for c in lt.captures_iter(src) {
        let at = c.get(0).unwrap().start();
        let head = &src[src[..at].rfind('\n').map_or(0, |i| i + 1)..at];
        if !crate::contains_word(head, "while") || paused_tokio(src, at) {
            continue; // 断言里的那一形归 rs-upper
        }
        let rhs = &c[3];
        let ms = match c.get(2).map(|m| m.as_str()) {
            Some("secs") => rhs
                .trim()
                .split(|ch: char| !ch.is_ascii_digit() && ch != '_')
                .next()
                .map(|n| num(n) * 1000.0),
            Some("millis") => rhs
                .trim()
                .split(|ch: char| !ch.is_ascii_digit() && ch != '_')
                .next()
                .map(num),
            _ => rs_deadline_ms(rhs, &bound),
        };
        if !rhs.contains(RS_CEILING) && ms.is_some_and(|ms| ms >= 1000.0) {
            v.push(Hit {
                form: "rs-wait",
                line: line_at(src, at),
                text: line_text(src, at),
            });
        }
    }
    // rs-upper：断言里拿量出来的耗时比上界。
    let took_re = re!(
        r"let\s+(?:mut\s+)?([a-z_][a-z0-9_]*)\s*(?::[^=;]*)?=\s*[^;]*(?:\.elapsed\(\)|duration_since\()"
    );
    let took: Vec<String> = took_re
        .captures_iter(src)
        .map(|c| c[1].to_string())
        .collect();
    let mut subj = vec![r"\.elapsed\(\)".to_string()];
    subj.extend(took.iter().map(|t| format!(r"\b{t}\b")));
    let upper = Regex::new(&format!(
        r"(?:{})[\w.()]*\s*<=?\s*([^,&|]*)",
        subj.join("|")
    ))
    .unwrap();
    let assert = re!(r"\b(?:debug_)?assert!\s*\(");
    for m in assert.find_iter(src) {
        let span = paren_span(src, m.end() - 1);
        if !span.ends_with(')') || span.len() > 4000 {
            continue; // 没配平（括号在字符串里）⇒ 这一段认不准，不猜
        }
        for c in upper.captures_iter(span) {
            let rhs = &c[1];
            let whole = c.get(0).unwrap();
            // 名字是路径的一段（`std::time::…`）不是那个绑定。
            let path_seg = span[..whole.start()].ends_with("::")
                || span[whole.start()..]
                    .split(|ch: char| !(ch.is_alphanumeric() || ch == '_'))
                    .next()
                    .is_some_and(|w| span[whole.start() + w.len()..].starts_with("::"));
            if path_seg || rhs.trim_start().starts_with('<') || rhs.contains(RS_CEILING) {
                continue;
            }
            let at = m.start() + c.get(0).unwrap().start();
            if paused_tokio(src, at) {
                continue;
            }
            v.push(Hit {
                form: "rs-upper",
                line: line_at(src, at),
                text: line_text(src, at),
            });
        }
    }
    v.sort_by_key(|h| h.line);
    v.dedup();
    v
}

/// `close` 指着的 `)` 是不是一条用例 / 钩子调用（`it(` · `test.each(…)(` · `beforeAll(` …）的收尾：
/// 往回配平到它的 `(`，看前面的调用名。`setTimeout(() => {…}, 0)` 这种不算。
fn closes_a_test_call(src: &str, close: usize) -> bool {
    let b = src.as_bytes();
    let mut depth = 0i32;
    let mut i = close as isize;
    while i >= 0 {
        match b[i as usize] {
            b')' => depth += 1,
            b'(' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
        i -= 1;
    }
    if i <= 0 {
        return false;
    }
    let head = src[..i as usize].trim_end();
    if head.ends_with(')') {
        return true; // `it.each(rows)(…)` · `it.skipIf(x)(…)`
    }
    let name: String = head
        .chars()
        .rev()
        .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '.')
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    let last = name.rsplit('.').next().unwrap_or("");
    let first = name.split('.').next().unwrap_or("");
    const CALLS: &[&str] = &[
        "it",
        "test",
        "describe",
        "suite",
        "bench",
        "beforeAll",
        "beforeEach",
        "afterAll",
        "afterEach",
    ];
    CALLS.contains(&first) || CALLS.contains(&last)
}

pub(super) fn ts_hits(src: &str) -> Vec<Hit> {
    let mut v = Vec::new();
    let mut push = |form: &'static str, at: usize| {
        v.push(Hit {
            form,
            line: line_at(src, at),
            text: line_text(src, at),
        })
    };
    let opt = re!(r"\b(timeout|testTimeout|hookTimeout)\s*:\s*([^,}\n]+)");
    for c in opt.captures_iter(src) {
        if !ts_ceiling(&c[2]) {
            push("ts-timeout", c.get(0).unwrap().start());
        }
    }
    let trailing = re!(r"(?m)^\s*\}\s*,\s*([0-9][0-9_]*|[A-Za-z_][A-Za-z0-9_]*)\s*,?\s*\)");
    for c in trailing.captures_iter(src) {
        let whole = c.get(0).unwrap();
        if !ts_ceiling(&c[1]) && closes_a_test_call(src, whole.end() - 1) {
            push("ts-trailing", whole.start());
        }
    }
    let waitfor = re!(r"\bvi\.(waitFor|waitUntil)\s*\(");
    for m in waitfor.find_iter(src) {
        if !ts_ceiling(paren_span(src, m.end() - 1)) {
            push("ts-waitfor", m.start());
        }
    }
    let took_re =
        re!(r"(?:const|let)\s+(\w+)\s*=\s*[^;\n]*(?:performance\.now\(\)|Date\.now\(\))\s*-\s*\w");
    for c in took_re.captures_iter(src) {
        let id = regex::escape(&c[1]);
        let cmp = Regex::new(&format!(
            r"\b{id}\s*<=?\s*([^,;)]+)|expect\(\s*{id}\b[^;]*?\.toBeLessThan(?:OrEqual)?\(([^)]*)\)"
        ))
        .unwrap();
        for k in cmp.captures_iter(src) {
            let rhs = k.get(1).or(k.get(2)).map_or("", |m| m.as_str());
            if !ts_ceiling(rhs) {
                push("ts-upper", k.get(0).unwrap().start());
            }
        }
    }
    v.sort_by_key(|h| h.line);
    v.dedup();
    v
}

pub(super) fn kt_hits(src: &str) -> Vec<Hit> {
    let mut v = Vec::new();
    let mut push = |form: &'static str, at: usize| {
        v.push(Hit {
            form,
            line: line_at(src, at),
            text: line_text(src, at),
        })
    };
    let test = re!(r"@Test\s*\(\s*timeout\s*=\s*([^)]*)\)");
    for c in test.captures_iter(src) {
        if !c[1].contains(KT_CEILING) {
            push("kt-test-timeout", c.get(0).unwrap().start());
        }
    }
    let wt = re!(r"\bwithTimeout(?:OrNull)?\s*\(");
    let scope = re!(r"\b(runTest|runBlocking)\b");
    for m in wt.find_iter(src) {
        let nearest = scope
            .find_iter(&src[..m.start()])
            .last()
            .map(|s| s.as_str());
        if nearest == Some("runBlocking") && !paren_span(src, m.end() - 1).contains(KT_CEILING) {
            push("kt-withtimeout", m.start());
        }
    }
    let wu = re!(r"\.waitUntil\b\s*(\([^)]*\))?");
    for c in wu.captures_iter(src) {
        if !c.get(1).is_some_and(|a| a.as_str().contains(KT_CEILING)) {
            push("kt-waituntil", c.get(0).unwrap().start());
        }
    }
    let dl = re!(r"System\.(?:currentTimeMillis|nanoTime)\(\)\s*\+\s*([^\n]*)");
    for c in dl.captures_iter(src) {
        if !c[1].contains(KT_CEILING) {
            push("kt-deadline", c.get(0).unwrap().start());
        }
    }
    v.sort_by_key(|h| h.line);
    v.dedup();
    v
}

pub(super) fn sh_hits(src: &str) -> Vec<Hit> {
    let mut v = Vec::new();
    let to = re!(
        r#"(?m)(?:(?:^|[\s;(|&!`])timeout|"\$TIMEOUT")\s+(?:-[a-zA-Z-]+(?:[ =]\S+)?\s+)*([0-9][0-9.]*[smh]?)\b"#
    );
    for c in to.captures_iter(src) {
        let at = c.get(1).unwrap().start();
        v.push(Hit {
            form: "sh-timeout",
            line: line_at(src, at),
            text: line_text(src, at),
        });
    }
    let lines: Vec<&str> = src.lines().collect();
    let seq = re!(
        r"\bfor\s+\w+\s+in\s+\$\(seq\b|\bfor\s*\(\(|\bfor\s+\w+\s+in\s+[0-9]+(?:\s+[0-9]+){2,}\s*;"
    );
    for (i, l) in lines.iter().enumerate() {
        if !seq.is_match(l) {
            continue;
        }
        let window = lines[i..(i + 4).min(lines.len())].join("\n");
        if crate::contains_word(&window, "sleep") && !window.contains(SH_CEILING) {
            v.push(Hit {
                form: "sh-poll",
                line: i + 1,
                text: l.trim().to_string(),
            });
        }
    }
    // sh-upper：`X=$(( $(date …) - … ))` 一类量出来的耗时，后面拿 `-lt` / `-le` 比。
    let took =
        re!(r"(?m)\b([A-Za-z_][A-Za-z0-9_]*)=\$\(\([^\n]*(?:date \+%s|EPOCHREALTIME|c2ms)[^\n]*-");
    for c in took.captures_iter(src) {
        let id = regex::escape(&c[1]);
        let cmp = Regex::new(&format!(r#"\$\{{?{id}\}}?"?\s+-(?:lt|le)\b"#)).unwrap();
        for m in cmp.find_iter(src) {
            v.push(Hit {
                form: "sh-upper",
                line: line_at(src, m.start()),
                text: line_text(src, m.start()),
            });
        }
    }
    v.sort_by_key(|h| h.line);
    v.dedup();
    v
}

/// 从 `open`（指着 `{`）起到配平的 `}` 为止那一段；不配平就取到文件尾。
fn brace_span(src: &str, open: usize) -> &str {
    let mut depth = 0i32;
    for (i, c) in src[open..].char_indices() {
        match c {
            '{' => depth += 1,
            '}' => {
                depth -= 1;
                if depth == 0 {
                    return &src[open..open + i + 1];
                }
            }
            _ => {}
        }
    }
    &src[open..]
}

/// rs-poll：`for _ in 0..N { … break … sleep(…) }` / `(0..N).any(|_| { … sleep(…) … })`：拿圈数 × 睡眠当期限
/// （等的是圈里那个条件；圈数改成 `guard_core::wall::rounds()`，到兜底的那个数才停）。
/// 圈里没有 `break` / `return` 的不是在等什么（固定做几遍），不算。虚拟时间里的不算。
pub(super) fn rs_poll_hits(src: &str) -> Vec<Hit> {
    let masked = crate::code_only(src);
    let sleep = re!(r"\bsleep\s*\(");
    let mut v = Vec::new();
    let mut push = |at: usize| {
        v.push(Hit {
            form: "rs-poll",
            line: line_at(src, at),
            text: line_text(src, at),
        })
    };
    let for_n = re!(r"\bfor\s+_\w*\s+in\s+0\s*\.\.=?\s*[0-9][0-9_]*\s*\{");
    for m in for_n.find_iter(&masked) {
        let body = brace_span(&masked, m.end() - 1);
        if sleep.is_match(body)
            && re!(r"\bbreak\b|\breturn\b").is_match(body)
            && !paused_tokio(src, m.start())
        {
            push(m.start());
        }
    }
    let any_n =
        re!(r"\(\s*0\s*\.\.=?\s*[0-9][0-9_]*\s*\)\s*\.\s*(?:any|find|find_map|position|all)\s*\(");
    for m in any_n.find_iter(&masked) {
        let body = paren_span(&masked, m.end() - 1);
        if sleep.is_match(body) && !paused_tokio(src, m.start()) {
            push(m.start());
        }
    }
    v
}

// ───────────────────── 睡一会儿再断言（10-11 tools2 补） ─────────────────────

/// `at` 往外一层层找包着它的 `{`（在抹掉串与注释的文本上数括号），返回每一层 `{` 前面那段头
/// （从上一个 `;` / `{` / `}` 到这个 `{`），由里往外；碰到函数那一层为止（含它）。闭包与 async 块照样往外找：
/// 轮询圈里的一片常常包在 `rounds().any(|_| { … })` / `find_map(|_| …or_else(|| { … }))` 这种闭包里。
fn rs_enclosing_heads(masked: &str, at: usize) -> Vec<String> {
    let b = masked.as_bytes();
    let mut heads = Vec::new();
    let mut i = at;
    loop {
        let mut depth = 0i32;
        let mut open = None;
        while i > 0 {
            i -= 1;
            match b[i] {
                b'}' => depth += 1,
                b'{' => {
                    if depth == 0 {
                        open = Some(i);
                        break;
                    }
                    depth -= 1;
                }
                _ => {}
            }
        }
        let Some(o) = open else { return heads };
        let from = masked[..o].rfind([';', '{', '}']).map_or(0, |k| k + 1);
        let head = masked[from..o].to_string();
        let stop = re!(r"\bfn\b").is_match(&head);
        heads.push(head);
        if stop {
            return heads;
        }
        i = o;
    }
}

/// rs-sleep：不在轮询圈里的一次 `sleep(…)`（`thread::sleep` · `tokio::time::sleep` · 绑成 `sleep` 的闭包）⇒ 一律算
/// 「睡一会儿再看」（后面紧跟断言、藏进辅助函数、隔几句才判，都是这一形）。轮询圈 ＝ `loop` / `while` / `for` / `wall::rounds()` 那一圈。
/// 虚拟时间（`start_paused` / `time::pause()`）里的不算。
pub(super) fn rs_sleep_hits(src: &str) -> Vec<Hit> {
    let masked = crate::code_only(src);
    let call = re!(r"\bsleep\s*\(");
    let poll = re!(r"\b(loop|while|for)\b|\brounds\(\)|\(0\.\.[\w_]+\)\.(any|all|find|find_map)\(");
    let mut v = Vec::new();
    for m in call.find_iter(&masked) {
        let ls = masked[..m.start()].rfind('\n').map_or(0, |k| k + 1);
        let before = &masked[ls..m.start()];
        // 定义处（`fn sleep(` · `let sleep = |ms| …sleep(…)` 那一行）不是一次调用。
        if before.trim_end().ends_with("fn") || re!(r"=\s*(?:move\s*)?\|").is_match(before) {
            continue;
        }
        if paused_tokio(src, m.start()) {
            continue;
        }
        if rs_enclosing_heads(&masked, m.start())
            .iter()
            .any(|h| poll.is_match(h))
        {
            continue; // 轮询圈里的一片：等的是圈的条件，上限归 rs-wait 那几形
        }
        v.push(Hit {
            form: "rs-sleep",
            line: line_at(src, m.start()),
            text: line_text(src, m.start()),
        });
    }
    v
}

/// 一行里 `at` 之前单引号 / 双引号各出现几次是奇数 ⇒ `at` 在引号里。
fn sh_in_quotes(line: &str, at: usize) -> bool {
    let head = &line[..at];
    head.matches('\'').count() % 2 == 1 || head.matches('"').count() % 2 == 1
}

/// 脚本里每一圈 `do … done` 的行区间（含两头），与那一圈是不是轮询（体里有 `break` / `return`，或是 `until` / `while` 圈）。
fn sh_loops(lines: &[&str]) -> Vec<(usize, usize, bool)> {
    let word = re!(r"(?:^|[\s;&|])(do|done|until|while)(?:$|[\s;&|])");
    let mut stack: Vec<(usize, bool)> = Vec::new();
    let mut out = Vec::new();
    let mut cond = false;
    for (i, l) in lines.iter().enumerate() {
        let mut k = 0;
        while let Some(c) = word.captures_at(l, k) {
            let w = c.get(1).unwrap();
            k = w.end();
            if sh_in_quotes(l, w.start()) {
                continue;
            }
            match w.as_str() {
                "until" | "while" => cond = true,
                "do" => {
                    stack.push((i, cond));
                    cond = false;
                }
                _ => {
                    if let Some((a, c)) = stack.pop() {
                        let body = lines[a..=i].join("\n");
                        let poll = c || re!(r"\bbreak\b|\breturn\b").is_match(&body);
                        out.push((a, i, poll));
                    }
                }
            }
        }
    }
    out
}

/// sh-sleep：前台的 `sleep N`（不在引号里、不是 `… &` 放后台、不是 `<(sleep …)` 那根管子），不在轮询圈里 ⇒
/// 「睡一会儿再看」。e2e 脚本里 sleep 之后就是去看结果（下一条命令、下一个用例），不再分后面是不是断言。
pub(super) fn sh_sleep_hits(src: &str) -> Vec<Hit> {
    let lines: Vec<&str> = src.lines().collect();
    let loops = sh_loops(&lines);
    let cmd = re!(r#"(?:^|[;&|]|\bthen|\bdo|\belse|\{)\s*sleep\s+("?\$\{?\w+\}?"?|[0-9][0-9.]*)"#);
    let heredoc = re!(r#"<<-?\s*['"]?([A-Za-z_][A-Za-z0-9_]*)['"]?"#);
    let mut v = Vec::new();
    let mut doc_end: Option<String> = None;
    for (i, l) in lines.iter().enumerate() {
        // here-doc 的正文是写进文件 / 喂给命令的字，不是这份脚本自己跑的命令。
        if let Some(end) = &doc_end {
            if l.trim() == end {
                doc_end = None;
            }
            continue;
        }
        if let Some(c) = heredoc.captures(l) {
            if !sh_in_quotes(l, c.get(0).unwrap().start()) {
                doc_end = Some(c[1].to_string());
            }
        }
        for c in cmd.captures_iter(l) {
            let at = c.get(0).unwrap().start();
            let end = c.get(0).unwrap().end();
            let pre = &l[..at];
            if sh_in_quotes(l, at)
                || pre.ends_with(SH_PROC_SUBST)
                || pre.ends_with(SH_CMD_SUBST)
                || re!(r"^\s*&(?:[^&]|$)").is_match(&l[end..])
            {
                continue;
            }
            let inner = loops
                .iter()
                .filter(|(a, b, _)| *a <= i && i <= *b)
                .min_by_key(|(a, b, _)| b - a);
            if inner.is_some_and(|(_, _, poll)| *poll) {
                continue;
            }
            v.push(Hit {
                form: "sh-sleep",
                line: i + 1,
                text: l.trim().to_string(),
            });
        }
    }
    v
}

/// `span`（`(…)` 带括号）里的顶层实参，各自去掉首尾空白。
fn top_args(span: &str) -> Vec<&str> {
    let inner = &span[1..span.len().saturating_sub(1).max(1)];
    let mut out = Vec::new();
    let (mut depth, mut from) = (0i32, 0usize);
    for (i, c) in inner.char_indices() {
        match c {
            '(' | '[' | '{' | '<' => depth += 1,
            ')' | ']' | '}' | '>' => depth -= 1,
            ',' if depth == 0 => {
                out.push(inner[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
    }
    if !inner[from..].trim().is_empty() {
        out.push(inner[from..].trim());
    }
    out
}

/// rs-ms-arg 的一侧：期限形参。名以 `_ms` / `_secs` 结尾，且函数体里拿它造 `Duration`（`from_millis(p` / `from_secs(p`）
/// 或与量出来的耗时（`elapsed` / `waited`）比。回 `(函数名, 第几个实参, 是不是秒)`；方法（带 `self`）不认。
pub(super) fn rs_deadline_params(src: &str) -> Vec<(String, usize, bool)> {
    let def = re!(r"\bfn\s+([A-Za-z_][A-Za-z0-9_]*)\s*(?:<[^>]*>)?\s*\(");
    let mut out = Vec::new();
    for c in def.captures_iter(src) {
        let open = c.get(0).unwrap().end() - 1;
        let sig = paren_span(src, open);
        let params = top_args(sig);
        if params.first().is_some_and(|p| p.contains("self")) {
            continue;
        }
        let after = open + sig.len();
        let Some(brace) = src[after..].find('{').map(|i| after + i) else {
            continue;
        };
        let body = brace_span(src, brace);
        for (i, p) in params.iter().enumerate() {
            let name = p
                .split(':')
                .next()
                .unwrap_or("")
                .trim()
                .trim_start_matches("mut ")
                .trim();
            let secs = name.ends_with(SECS_SUFFIX);
            if !(secs || name.ends_with(MS_SUFFIX)) {
                continue;
            }
            let used = body.contains(&format!("from_millis({name}"))
                || body.contains(&format!("from_secs({name}"))
                || body.lines().any(|l| {
                    crate::contains_word(l, name)
                        && MEASURED_STEMS.iter().any(|stem| starts_a_word(l, stem))
                });
            if used {
                out.push((c[1].to_string(), i, secs));
            }
        }
    }
    out
}

/// rs-ms-arg 的另一侧：调 `params` 里那几个函数时，期限那一格给了 ≥ 1 秒的整数字面量。
pub(super) fn rs_ms_arg_hits(src: &str, params: &[(String, usize, bool)]) -> Vec<Hit> {
    let mut v = Vec::new();
    for (name, at, secs) in params {
        for (start, _) in src.match_indices(name.as_str()) {
            let end = start + name.len();
            let before = src[..start].chars().next_back();
            if before.is_some_and(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.')
                || src[..start].trim_end().ends_with("fn")
                || !src[end..].trim_start().starts_with('(')
            {
                continue;
            }
            let open = end + src[end..].find('(').unwrap_or(0);
            let args = top_args(paren_span(src, open));
            let Some(arg) = args.get(*at) else { continue };
            if !re!(r"^[0-9][0-9_]*$").is_match(arg) {
                continue;
            }
            let ms = num(arg) * if *secs { 1000.0 } else { 1.0 };
            if ms >= 1000.0 {
                v.push(Hit {
                    form: "rs-ms-arg",
                    line: line_at(src, start),
                    text: line_text(src, start),
                });
            }
        }
    }
    v
}

fn hits_for(lang: &str, src: &str) -> Vec<Hit> {
    match lang {
        "rs" => [rs_hits(src), rs_poll_hits(src), rs_sleep_hits(src)].concat(),
        "ts" => ts_hits(src),
        "kt" => kt_hits(src),
        "sh" => [sh_hits(src), sh_sleep_hits(src)].concat(),
        _ => unreachable!(),
    }
}

// ───────────────────────────── 判据 ─────────────────────────────

fn all_hits() -> (usize, Vec<(String, Hit)>) {
    let mut n = 0;
    let mut v = Vec::new();
    let mut bodies = Vec::new();
    for rel in files() {
        let Some(lang) = lang_of(&rel) else { continue };
        n += 1;
        let raw = read(&rel);
        let b = body_of(&rel, lang, &raw);
        bodies.push((rel, lang, b));
    }
    // 期限形参跨文件认：定义在台架里、调用在各份测试里。
    let params: Vec<(String, usize, bool)> = bodies
        .iter()
        .filter(|(_, lang, _)| *lang == "rs")
        .flat_map(|(_, _, b)| rs_deadline_params(b))
        .collect();
    for (rel, lang, b) in &bodies {
        let mut hs = hits_for(lang, b);
        if *lang == "rs" {
            hs.extend(rs_ms_arg_hits(b, &params));
        }
        for h in hs {
            v.push((rel.clone(), h));
        }
    }
    (n, v)
}

#[test]
fn w2_no_wall_clock_bound_in_the_gated_tests_but_the_ceiling() {
    let (n, hits) = all_hits();
    assert!(n > 1000, "人群不空（读到 {n} 份测试源）");
    let mut used = vec![false; EXEMPT.len()];
    let mut bad = Vec::new();
    for (rel, h) in &hits {
        let ex = EXEMPT.iter().position(|(f, form, needle, _)| {
            f == rel && *form == h.form && h.text.contains(needle)
        });
        match ex {
            Some(i) => used[i] = true,
            None => bad.push(format!("{rel}:{} [{}] {}", h.line, h.form, h.text)),
        }
    }
    let dead: Vec<_> = EXEMPT
        .iter()
        .zip(&used)
        .filter(|(_, u)| !**u)
        .map(|(e, _)| format!("{} [{}] {}", e.0, e.1, e.2))
        .collect();
    assert!(
        dead.is_empty(),
        "例外表里这几行一处都没命中（死行，删掉）：\n  {}",
        dead.join("\n  ")
    );
    let forms: BTreeMap<&str, &str> = FORMS.iter().map(|(f, _, why)| (*f, *why)).collect();
    assert!(
        bad.is_empty(),
        "{} 处按墙钟判的上限不是那个兜底的数（{} 秒，`guard_core::wall::CEILING` / TS·Kotlin `WALL_CEILING_MS` / e2e `$WALL_CEILING_S`）。\n\
         判快慢的改计步数 / 计调用次数 / 注入钟，真看速度的搬进 `tests/benches/`；只是兜底的换成那个数。\n\
         几形的意思：\n  {}\n命中：\n  {}",
        bad.len(),
        crate::wall::CEILING_SECS,
        forms.iter().map(|(f, w)| format!("{f}：{w}")).collect::<Vec<_>>().join("\n  "),
        bad.join("\n  ")
    );
}

#[test]
fn w1_the_ceiling_is_one_number_everywhere() {
    let secs = crate::wall::CEILING_SECS;
    assert_eq!(crate::wall::CEILING, std::time::Duration::from_secs(secs));
    let ms_def = re!(r"WALL_CEILING_MS\s*(?::\s*\w+\s*)?=\s*([0-9][0-9_]*)L?\b");
    let ts = read(TS_CEILING_FILE);
    let got: Vec<f64> = ms_def.captures_iter(&ts).map(|c| num(&c[1])).collect();
    assert_eq!(
        got,
        vec![(secs * 1000) as f64],
        "{TS_CEILING_FILE} 里 `WALL_CEILING_MS` 恰好定义一次、等于 {secs} 秒"
    );
    let cfg = read(VITEST_CONFIG);
    for key in ["testTimeout", "hookTimeout"] {
        assert!(
            Regex::new(&format!(r"\b{key}\s*:\s*WALL_CEILING_MS\b")).unwrap().is_match(&cfg),
            "{VITEST_CONFIG} 的 `{key}` 不是 `WALL_CEILING_MS`（vitest 默认 5 秒 / 10 秒，忙机上会撞）"
        );
    }
    let mut kt = Vec::new();
    for rel in files() {
        // 截图台架不在门禁里，但它等页面起好用的也是这一个数（发版前与合并时手跑）。
        if lang_of(&rel) == Some("kt") || rel == SHOTS_RUNNER {
            for c in ms_def.captures_iter(&read(&rel)) {
                kt.push((rel.clone(), num(&c[1])));
            }
        }
    }
    assert!(
        !kt.is_empty(),
        "Kotlin 测试源里一处 `WALL_CEILING_MS` 都没定义 —— 下面那条恒真"
    );
    let wrong: Vec<_> = kt
        .iter()
        .filter(|(_, v)| *v != (secs * 1000) as f64)
        .collect();
    assert!(
        wrong.is_empty(),
        "Kotlin 里这几处 `WALL_CEILING_MS` 不是 {secs} 秒：{wrong:?}"
    );
    let sh = read(SH_ENV);
    let sh_def = re!(r"(?m)^\s*(?:export\s+)?WALL_CEILING_S=([0-9]+)\s*$");
    let got: Vec<f64> = sh_def.captures_iter(&sh).map(|c| num(&c[1])).collect();
    assert_eq!(
        got,
        vec![secs as f64],
        "{SH_ENV} 里 `WALL_CEILING_S` 恰好定义一次、等于 {secs}"
    );
}

#[test]
fn w3_every_e2e_script_that_reads_the_ceiling_sources_the_sandbox_env() {
    let mut users = 0;
    let mut bad = Vec::new();
    for rel in files() {
        if lang_of(&rel) != Some("sh") || rel == SH_ENV {
            continue;
        }
        // 在剥了整行注释的正文上认那一行 source：注释里、echo 里提一句 `sandbox-env.sh` 都不算 source 过。
        let src = body_of(&rel, "sh", &read(&rel));
        if src.contains(SH_CEILING) {
            users += 1;
            if !src.lines().any(sources_sandbox_env) {
                bad.push(rel);
            }
        }
    }
    assert!(
        users > 0,
        "没有一份 e2e 脚本用到 `{SH_CEILING}` —— 本条恒真"
    );
    assert!(
        bad.is_empty(),
        "这几份用了 `{SH_CEILING}` 却没 source `sandbox-env.sh`：{bad:?}"
    );
}

// ───────────────────────────── 认法自检 ─────────────────────────────

/// W3 的认法：只认行首 `.` / `source` 读进 `sandbox-env.sh` 的那一行。
#[test]
fn w3_only_a_source_line_counts() {
    for yes in [
        ". \"$(cd \"$(dirname \"$0\")\" && pwd)/sandbox-env.sh\"  # 清掉继承来的环境",
        "  source \"$HERE/../sandbox-env.sh\"",
    ] {
        assert!(sources_sandbox_env(yes), "source 那一行没认出来：{yes}");
    }
    for no in [
        "echo \"先读 sandbox-env.sh\"",
        ". \"$HERE/other.sh\"  # 不是 sandbox-env.sh",
        "x=sandbox-env.sh",
    ] {
        assert!(!sources_sandbox_env(no), "没 source 却算成 source 了：{no}");
    }
}

fn forms_of(h: &[Hit]) -> Vec<&'static str> {
    h.iter().map(|h| h.form).collect()
}

#[test]
fn w4_rust_forms_are_told_apart() {
    let red = "fn a() {\n\
        let _ = rx.recv_timeout(Duration::from_secs(5)).unwrap();\n\
        let d = std::time::Instant::now() + Duration::from_millis(2_000);\n\
        let w = Duration::from_millis(200);\n\
        let _ = rx.recv_timeout(w * 20);\n\
        while t0.elapsed().as_secs() < 20 {}\n\
        let took = t0.elapsed();\n\
        assert!(took >= Duration::from_millis(600) && took < Duration::from_secs(3), \"x\");\n\
        assert!(t1.elapsed() < Duration::from_secs(1));\n\
        let f = tokio::time::timeout(std::time::Duration::from_secs(5), async { sleep(Duration::from_millis(10)) });\n\
        c.set_read_timeout(Some(Duration::from_secs(10)));\n\
    }\n";
    assert_eq!(
        forms_of(&rs_hits(red)),
        vec![
            "rs-wait", "rs-wait", "rs-wait", "rs-wait", "rs-upper", "rs-upper", "rs-wait",
            "rs-wait"
        ]
    );
    let paused = "#[tokio::test(start_paused = true)]\nasync fn p() { let _ = tokio::time::timeout(Duration::from_secs(5), x).await; }\n\
        #[test]\nfn q() { let _ = rx.recv_timeout(Duration::from_secs(5)); }\n";
    assert_eq!(
        forms_of(&rs_hits(paused)),
        vec!["rs-wait"],
        "虚拟时间那条不算、真钟那条算"
    );
    let green = "fn a() {\n\
        let _ = rx.recv_timeout(guard_core::wall::CEILING).unwrap();\n\
        assert!(rx.recv_timeout(Duration::from_millis(400)).is_err());\n\
        let d = std::time::Instant::now() + guard_core::wall::CEILING;\n\
        let took = t0.elapsed();\n\
        assert!(took >= Duration::from_millis(600));\n\
        assert!(took < guard_core::wall::CEILING, \"x\");\n\
        assert_eq!(next_backoff(Duration::from_secs(2)), Duration::from_secs(4));\n\
    }\n";
    assert_eq!(rs_hits(green), vec![]);
}

#[test]
fn w4_ts_forms_are_told_apart() {
    let red = "it(\"a\", { timeout: 30_000 }, async () => {});\n\
        it(\"b\", () => {\n\
        }, 60_000);\n\
        await vi.waitFor(() => expect(x).toBe(1));\n\
        const dt = Date.now() - t0;\n\
        ok(dt < 3000, \"slow\");\n";
    assert_eq!(
        forms_of(&ts_hits(red)),
        vec!["ts-timeout", "ts-trailing", "ts-waitfor", "ts-upper"]
    );
    let green = "it(\"a\", { timeout: WALL_CEILING_MS }, async () => {});\n\
        await vi.waitFor(() => expect(x).toBe(1), { timeout: WALL_CEILING_MS });\n\
        for (let i = 0; i < 4; i++) await new Promise((r) => setTimeout(r, 0));\n\
        const ms = performance.now() - t0;\n\
        console.log(ms);\n\
        }, [a, b]);\n\
        setTimeout(() => {\n\
        }, 0);\n\
        it.each(rows)(\"x\", () => {\n\
        });\n";
    assert_eq!(ts_hits(green), vec![]);
    assert_eq!(
        forms_of(&ts_hits("it.skipIf(!x)(\"a\", () => {\n}, 5_000);\n")),
        vec!["ts-trailing"]
    );
}

#[test]
fn w4_kotlin_forms_are_told_apart() {
    let red = "@Test(timeout = 15_000L)\nfun a() = runBlocking { withTimeout(5_000L) { x() } }\n\
        composeRule.waitUntil(timeoutMillis = 15_000) { y }\ncomposeRule.waitUntil { y }\n\
        val deadline = System.currentTimeMillis() + 5000\n";
    assert_eq!(
        forms_of(&kt_hits(red)),
        vec![
            "kt-test-timeout",
            "kt-withtimeout",
            "kt-waituntil",
            "kt-waituntil",
            "kt-deadline"
        ]
    );
    let green = "@Test(timeout = WALL_CEILING_MS)\nfun a() = runBlocking { withTimeout(WALL_CEILING_MS) { x() } }\n\
        fun b() = runTest { withTimeout(1_000) { y() } }\n\
        composeRule.waitUntil(timeoutMillis = WALL_CEILING_MS) { y }\n";
    assert_eq!(kt_hits(green), vec![]);
}

#[test]
fn w4_shell_forms_are_told_apart() {
    let red = "timeout 30 \"$X\" a\nout=$(timeout 4 script -q)\nfor i in $(seq 1 200); do grep -q x f && break; sleep 0.05; done\n\
        \"$TIMEOUT\" 6 \"$D\"\nfor ((i=0; i<to*2; i++)); do sleep 0.5; done\n\
        _ms=$(( ($(date +%s%N) - _t0) / 1000000 ))\n[ \"$_ms\" -lt 5000 ] && echo y\n";
    assert_eq!(
        forms_of(&sh_hits(red)),
        vec![
            "sh-timeout",
            "sh-timeout",
            "sh-poll",
            "sh-timeout",
            "sh-poll",
            "sh-upper"
        ]
    );
    let green = "timeout \"$WALL_CEILING_S\" \"$X\" a\nfor i in $(seq 30); do echo $i; done\n# timeout 5 x\n\
        for ((i=0; i<WALL_CEILING_S*2; i++)); do sleep 0.5; done\nwall_until '[ -f x ]'\n";
    assert_eq!(sh_hits(&body_of("tests/e2e/x.sh", "sh", green)), vec![]);
}

#[test]
fn w4_sleep_outside_a_poll_is_told_apart() {
    let red = "fn a() {\n\
        std::thread::sleep(Duration::from_millis(50));\n\
        assert!(done.load(SeqCst));\n\
    }\n\
    #[tokio::test]\nasync fn b() {\n\
        tokio::time::sleep(Duration::from_millis(5)).await;\n\
        let n = rx.len();\n\
        assert_eq!(n, 0, \"{}\", \"x\");\n\
    }\n\
    fn c() {\n\
        let sleep = |ms: u64| std::thread::sleep(Duration::from_millis(ms));\n\
        sleep(300);\n\
    }\n\
    fn settle(c: &C) { c.close(); std::thread::sleep(Duration::from_millis(200)); }\n\
    fn e() { let h = std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(50)); tx.send(1).unwrap(); }); h.join().unwrap(); }\n";
    assert_eq!(
        forms_of(&rs_sleep_hits(red)),
        vec!["rs-sleep", "rs-sleep", "rs-sleep", "rs-sleep", "rs-sleep"]
    );
    let green = "fn a() {\n\
        loop {\n\
            if ok() { break; }\n\
            std::thread::sleep(Duration::from_millis(20));\n\
        }\n\
        assert!(ok());\n\
        while t0.elapsed() < CEILING { match x() { Some(_) => std::thread::sleep(Duration::from_millis(5)), None => break } }\n\
        let up = guard_core::wall::rounds().any(|_| { let hit = ok(); if !hit { std::thread::sleep(Duration::from_millis(20)); } hit });\n\
        assert!(up);\n\
    }\n\
    #[tokio::test(start_paused = true)]\nasync fn p() { tokio::time::sleep(Duration::from_secs(5)).await; assert!(fired()); }\n\
    fn d() { let s = \"sleep(1); assert!(x)\"; }\n";
    assert_eq!(rs_sleep_hits(green), vec![]);
}

#[test]
fn w4_a_deadline_hidden_in_a_ms_parameter_is_told_apart() {
    let rig = "fn wait_for(x: &str, budget_ms: u64) -> bool {\n\
        let mut waited = 0;\n\
        while waited < budget_ms { waited += 100; }\n\
        false\n\
    }\n\
    fn poll(x: &str, limit_ms: u64) {\n\
        let mut waited_ms = 0;\n\
        while waited_ms < limit_ms { waited_ms += 100; }\n\
    }\n\
    fn hold(stamp_ms: u64) -> u64 { stamp_ms + 1 }\n\
    fn nap(d_secs: u64) { std::thread::sleep(Duration::from_secs(d_secs)); }\n";
    let params = rs_deadline_params(rig);
    assert_eq!(
        params,
        vec![
            ("wait_for".to_string(), 1, false),
            ("poll".to_string(), 1, false),
            ("nap".to_string(), 0, true)
        ],
        "期限形参认错了（`stamp_ms` 是数据不是期限；`waited_ms` 这种名字也是在量耗时）"
    );
    let red = "fn t() {\n    wait_for(\"a\", 20_000);\n    nap(5);\n}\n";
    assert_eq!(
        forms_of(&rs_ms_arg_hits(red, &params)),
        vec!["rs-ms-arg", "rs-ms-arg"]
    );
    let green = "fn t() {\n    wait_for(\"a\", 500);\n    hold(20_000);\n    wait_for(\"a\", CEILING_MS);\n    x.wait_for(\"a\", 9_000);\n}\n";
    assert_eq!(rs_ms_arg_hits(green, &params), vec![]);
}

#[test]
fn w4_rust_poll_is_told_apart() {
    let red = "fn a() {\n\
        for _ in 0..600 {\n\
            if done() { break; }\n\
            std::thread::sleep(Duration::from_millis(5));\n\
        }\n\
        let gone = (0..200).any(|_| { if x() { return true; } std::thread::sleep(Duration::from_millis(5)); false });\n\
    }\n";
    assert_eq!(forms_of(&rs_poll_hits(red)), vec!["rs-poll", "rs-poll"]);
    let green = "fn a() {\n\
        for _ in guard_core::wall::rounds() {\n\
            if done() { break; }\n\
            std::thread::sleep(Duration::from_millis(5));\n\
        }\n\
        for _ in 0..30 { press(); std::thread::sleep(Duration::from_millis(167)); }\n\
        for _ in 0..3 { if x() { break; } }\n\
    }\n\
    #[tokio::test(start_paused = true)]\nasync fn p() { for _ in 0..600 { if y() { break; } tokio::time::sleep(Duration::from_millis(5)).await; } }\n";
    assert_eq!(rs_poll_hits(green), vec![]);
}

#[test]
fn w4_shell_sleep_is_told_apart() {
    let red =
        "fire; sleep 1\n[ -f x ] || bad\nreset() { T kill-server; sleep 0.3; }\nsleep \"$GAP\"\n\
        for c in a b; do run \"$c\"; sleep 0.5; check \"$c\"; done\nif x; then sleep 2; fi\n";
    assert_eq!(
        forms_of(&sh_sleep_hits(red)),
        vec!["sh-sleep", "sh-sleep", "sh-sleep", "sh-sleep", "sh-sleep"]
    );
    let green = "tmux new-session -d -s a 'sleep 300'\nsleep 60 & pid=$!\nd --x < <(sleep 30) >o\n\
        for _i in $(seq 1 WALL_CEILING_S); do [ -s f ] && break; sleep 0.3; done\n\
        until [ -f x ]; do\n  sleep 0.05\ndone\nexec sleep 30\nprintf 'exec sleep 300\\n' > f\n\
        while :; do\n  grep -q y f && return 0\n  sleep 0.1\ndone\n\
        cat > f << 'EOF'\nsleep 300\nEOF\n";
    assert_eq!(sh_sleep_hits(green), vec![]);
    assert_eq!(
        forms_of(&sh_hits(
            "for _i in 1 2 3 4 5; do [ -s f ] && break; sleep 0.3; done\n"
        )),
        vec!["sh-poll"],
        "拿字面的圈数当期限也是那一形"
    );
}

#[test]
fn w4_the_population_is_what_the_gate_runs() {
    assert_eq!(lang_of("tests/frontend/ui/a.vitest.ts"), Some("ts"));
    assert_eq!(
        lang_of("tests/frontend/ui/cards/diff.test.ts"),
        None,
        "门禁只跑 `*.vitest.ts`"
    );
    assert_eq!(lang_of("vitest.config.ts"), Some("ts"));
    assert_eq!(lang_of("tests/backend/x_tests.rs"), Some("rs"));
    assert_eq!(lang_of("src/backend/main.rs"), Some("rs"));
    assert_eq!(
        lang_of("src/mobile/app/src/androidTest/kotlin/A.kt"),
        Some("kt")
    );
    assert_eq!(lang_of("src/mobile/app/src/main/kotlin/A.kt"), None);
    assert_eq!(lang_of("tests/e2e/backend-cc-bus.sh"), Some("sh"));
    assert_eq!(lang_of("tests/e2e/f40-suite.sh"), None);
    for (p, _) in SH_NOT_GATED {
        assert!(
            super::no_outside_refs::repo().join(p).exists(),
            "不跑表里的 {p} 还在"
        );
    }
    assert_eq!(lang_of("tests/evidence/relay-bench.rs"), None);
    assert_eq!(lang_of("tests/benches/s7_history_read.rs"), None);
    // 要台架的设备测（没给台架参数就整份跳过）照样在人群里：设备测入口不再按类过滤。
    const RIG_DEVICE_TEST: &str =
        "src/mobile/core-ssh/src/androidTest/kotlin/com/ccmonitor/mobile/core/ssh/RustTransportTest.kt";
    assert_eq!(lang_of(RIG_DEVICE_TEST), Some("kt"));
    assert!(
        Path::new(&super::no_outside_refs::repo().join(RIG_DEVICE_TEST)).is_file(),
        "要台架的那份设备测还在"
    );
}
