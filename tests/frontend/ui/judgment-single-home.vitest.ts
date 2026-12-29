/**
 * **判定只有一个家** 的机检。
 *
 * 守的要求（逐字）：
 * -：「2. 前端不许出现「口径」—— 凡是有对应 `*-core` crate 的判定，TS 侧零实现；」
 * -：「**一个判定只有一个家** | 同一条规则有两份实现，它们就会漂；而漂开的后果是静默的错，不是报错」
 * -：「**判据的人群要从文件系统全集来**，不从「配置里已经承认的那批」来」
 *
 * # 为什么按登记表认、不按名字猜
 *
 * LR2 现打过「按名字配」：`*-core` 的 `pub fn` 从 snake 换成 camel 去 TS 里找定义，只配上两处，
 * 而真正的重复（`shell-quote.ts` 那几个校验器）名字一个都对不上 —— 那把尺子看不见它要量的东西。
 * ⇒ 这里是一张**显式登记表**：每条判定写明它的 Rust 住址、TS 孪生叫什么（`defs`）、
 * 孪生的规则长什么样（`needles`，规则指纹 —— 字符集、区间、回落写法）。逐条的来历在
 *
 * # 四条
 *
 * 1. **人群两向（D5）**：盘上 `src/common/<crate>/src`（全部共享 crate，不再只看 `-core` 后缀）生产段的 `pub fn` / `pub const` / `pub static`
 *    名字全集 == [`CORE_ITEMS`] 的键全集（逐 crate）。新长一个 `*-core` 项而不登记 ⇒ 红 ——
 *    逼着回答「TS 里有没有它的孪生」。`guard-core` 整 crate 排出人群，理由现核：它在每一份提到它的
 *    `Cargo.toml` 里都只在 `[dev-dependencies]`（测试基础设施，不是产品判定）。
 * 2. **登记表自身两向**：`CORE_ITEMS` 指向的判定号都在、且那条判定的 `homes` 列了它；
 *    每条判定的每个 `homes` 都真的在（`crate::项` ⇒ 在 `CORE_ITEMS` 里且指回来；
 *    `路径::函数` ⇒ 那份 Rust 生产文件里恰好一处 `fn 函数`）。
 * 3. **TS 侧对登记名零实现**：状态 `zero` ⇒ `defs` 零处定义、`needles` 零处命中；
 *    状态 `open` ⇒ `defs` 各恰好一处定义、`needles` 命中数 == 登记数（恒等计数，纪律 7）。
 *    `open` 不是地板式豁免：孪生一旦没了（别路删了、或它自己漂没了）这一格就红，逼着翻成 `zero` —— 自退役。
 *    每条 `open` 写 `owner`（谁在做 / 等谁拍）与 `why`。
 * 4. **反空真**：扫到的 TS 生产文件非空；`open` 行的「恰好一处定义 / 指纹命中」就是探测器的阳性对照
 *    （探测器坏了 ⇒ `open` 行先红）；Rust 住址那一格同理。
 *
 * # 四个态（`zero` / `open` / `generated` / `mirror`）
 *
 * - `zero`：TS 侧没有这条判定 —— `defs` 零定义 · `needles` 零命中。
 * - `open`：孪生还在、等人 —— `defs` 恰一处 · `needles` 恒等计数 · 写 `owner` / `why`（自退役）。
 * - `generated`：「Rust 那侧把规则的**数据**导出成 `src/frontend/ui/generated/*.ts`，TS 只剩一个『按生成物求值』的薄壳」——
 *   `defs`（薄壳名，可空）恰一处 · `gone`（手写孪生）零定义 · `needles`（手写规则指纹）零命中 ·
 *   ⑤ 生成物里 `gen.exports` 真的导出 · 生产 TS 里从这份生成物 import 它们的文件集合 == `gen.importers`（两向）·
 *   ⑥ `parity`：两侧对同一份东西（`via`：金样或 Rust 源码）的测试都在、都提到它。
 * - `mirror`：「TS 那份原样留，登记为镜像 ＋ 跨语言对拍」，且有设计出处 —— `defs` 恰一处 · `needles` 恒等计数 ·
 *   ⑥ `parity` 同上 · `why` 必须点一个设计住址（`设计/NN §x` 或 `INVARIANTS §N`）。
 *
 * 另两格管 **Rust 内部并家之后不许长回来**（⑦）：`rustGone`（那份生产文件里 `fn 名` 零处）· `rustNeedles`（恒等计数）。
 *
 * # 买不到
 *
 * - `generated` 只证「薄壳读的是生成物、手写指纹不在」；薄壳自己那几行（例：空串先说「不能为空」）不判；
 *   生成物与 Rust 函数是两种写法（式子 vs 循环），一致性只由金样样本证。
 * - `mirror` 只证「对拍接着线」（测试在、提到了同一份金样），不证对拍本身写得对 —— 那是那几条测试自己的死值验。
 * - 标 `NONE` 的那些 `*-core` 项是**登记时**逐个读规则、按规则在 TS 里搜过得出的「没有孪生」——
 *   本判据只核它们在表里，**不核** TS 里真没有同义实现（语义判不动）。
 * - 指纹只抓「登记过的那几种写法」：换个名字、换种写法重写一遍，这里看不见。
 * - Rust 侧一条判定有几个家只判**登记过的并家**（⑦ `rustGone` / `rustNeedles`）；没登记的多家看不见。
 * - 人群只取共享 crate 的项：**后端模块里的判定在 TS 里长出孪生，这里看不见**。按「两侧都读的金样」认也认不出 ——
 *   两侧都读的金样多半是线上形状（后端写、界面解），按文件名分不出哪一份是规则对拍。
 * - `guard-core` 的 dev-only 现核只看下面 [`CARGO_TOMLS`] 列的那几份；仓里新长一份 `Cargo.toml` 不会自动进来。
 */
import { existsSync, readFileSync } from "node:fs";
import { posix, resolve } from "node:path";

import { describe, expect, it } from "vitest";

import { productionRsFiles, productionTsFiles } from "../../test-support/production-sources.ts";
import { REPO_ROOT } from "../../test-support/repo-root.ts";
import { stripComments } from "../../test-support/strip-comments.ts";
import { nonEmpty } from "../../test-support/non-empty.ts";

type JudgmentId =
  | "J1" | "J2" | "J3" | "J4" | "J5" | "J6" | "J7"
  | "J9" | "J10" | "J11" | "J12" | "J13" | "J14" | "J15" | "J16"
  | "J17" | "J18" | "J19" | "J20" | "J21" | "J22" | "J23" | "J24" | "J25" | "J27" | "J28" | "J29" | "J30" | "J31" | "J32" | "J33" | "J34" | "J35" | "J36" | "J37" | "J38" | "J39" | "J40" | "J41" | "J42" | "J43" | "J44" | "J45" | "J46" | "J47" | "J48" | "J49" | "J50" | "J51" | "J52" | "J53";

/** TS 孪生的规则指纹：一段字面子串（在**剥过注释**的生产代码里数）。`file` 缺席 = 全体生产段合计。 */
interface Needle {
  text: string;
  count: number;
  file?: string;
}

/** Rust 生产文件里的一段字面子串（剥注释后数），恒等计数。 */
interface RustNeedle {
  file: string;
  text: string;
  count: number;
}

/** `generated` 态：规则数据住哪份生成物、导出了哪几个名字、生产 TS 里谁读它（两向）。 */
interface Gen {
  file: string;
  exports: string[];
  importers: string[];
}

/** `generated` / `mirror` 态：两侧对的是同一份东西（`via`：共用金样或 Rust 源码），`tests` 是两侧（或一侧）读它的测试。 */
interface Parity {
  via: string;
  tests: string[];
}

interface Judgment {
  /** 这条判定判的是什么（一句）。 */
  what: string;
  /** Rust 住址：`<crate>::<项>`（`*-core`）或 `<仓内相对路径>::<fn 名>`。第一个是「唯一住址」（待定的行列全部现住址）。 */
  homes: string[];
  status: "zero" | "open" | "generated" | "mirror";
  /** TS 孪生的符号名（`function X` / `const X` …）。 */
  defs: string[];
  /** 已经删掉的孪生名（一行里删了一部分时用）：不论本行状态，都必须**零处定义**。 */
  gone?: string[];
  needles: Needle[];
  /** `generated` 必填。 */
  gen?: Gen;
  /** `generated` / `mirror` 必填。 */
  parity?: Parity;
  /** Rust 内部并家之后不许长回来：`路径::fn 名` ⇒ 那份生产文件里零处 `fn 名`。 */
  rustGone?: string[];
  /** 同上，按字面指纹（恒等计数）；`file` 以 `/` 结尾 ⇒ 那个目录下全部生产 `.rs` 合计。 */
  rustNeedles?: RustNeedle[];
  /** `open` 必填：谁在做 / 等谁拍。 */
  owner?: string;
  /** `open` / `mirror` 必填：为什么今天还在（`mirror` 要点一个设计住址）。 */
  why?: string;
}

/** `mirror` 的 `why` 必须点出它守的要求：`INVARIANTS §N`，或逐字引那一句「…」。 */
const DESIGN_ADDRESS = /INVARIANTS §\d+|「[^」]{4,}」/;

/**
 * 许登 `mirror` 的那几行（R1 / R4 那条例外：webview 同步调不到 Rust，生在界面里或逐秒变的字界面各留一份读口、对同一份金样）：
 * 取文插值 · 复制详情的整段（一件 · 合流）· 会走的钟。登记表里 `mirror` 的行与它两向相等，只许减。
 * 只对 webview：手机（Kotlin）同步调得到核心，这几条在手机一律只转调核心（`DesktopTwinTest.kt` 钉）。
 */
const MIRROR_EXCEPTIONS: readonly JudgmentId[] = ["J11", "J27", "J28"];

const LAUNCH_RS = "src/backend/control/sessions/launch/launch_render/ccm_invocation.rs"; // 起会话那一行的渲染（载荷那份删了，最可能长回来的地方跟着挪）

/**
 * ★ 登记表：判定 → 唯一住址，以及 TS 侧的孪生今天在不在。
 */
const JUDGMENTS: Record<JudgmentId, Judgment> = {
  J1: {
    what: "鉴权方式是否阻塞可选 · 账号种类缺省",
    homes: ["acct-core::auth_ready", "acct-core::auth_kind_from_manifest"],
    // 删的是 `accounts.ts` 里「缺席 = 旧后端 ⇒ 回落 loggedIn / 当订阅号」那一形：
    //   `authReady()` 包装（`a.authReady ?? a.loggedIn`）＋ `Account` 两格可缺。解码器早已逐键要求这两格。
    status: "zero",
    defs: ["authReady"],
    needles: [
      { text: "authReady ??", count: 0 },
      { text: "authReady?:", count: 0 },
      { text: "authKind?:", count: 0 },
    ],
  },
  J2: {
    what: "configDir 能不能拼进命令",
    // 规则整份（POSIX 形 ＋ 任一平台形 ＋ 拒绝集）搬进 `acct-core`：后端 `accounts_query.rs::is_safe_config_dir` 成转手的薄壳，
    //   调用行渲染器与后端 `control/sessions/launch/ccm` 直接用 `config_dir_ok`（载荷那一层那一份随它删了）。
    homes: [
      "acct-core::config_dir_posix_ok",
      "acct-core::config_dir_ok",
      "acct-core::config_dir_char_unsafe",
      "acct-core::is_deceptive_char",
    ],
    // 删 `shell-quote.ts::isValidConfigDir`（Rust 拒绝集的逐项手抄）；账号维度原样推，渲染侧判。
    status: "zero",
    defs: ["isValidConfigDir"],
    needles: [
      { text: "\\u2060-\\u2064", count: 0 },
      { text: 'includes("/../")', count: 0 },
    ],
  },
  J3: {
    what: "启动器（命令片段）能不能拼进命令（本机 · 远端载荷 · ccm 同一张白名单）",
    // 〔INVARIANTS §47 ③〕三处三条规则收成一张白名单，住共享 crate；本机那份私有函数删。
    homes: ["shell-quote-core::launcher_refused_char"],
    // 删 `shell-quote.ts::sanitizeRemoteLauncher`（同一字符集、却静默换成 claude —— D4 禁）；前端只留「空白 ⇒ 默认」。
    status: "zero",
    defs: ["sanitizeRemoteLauncher"],
    needles: [{ text: "[;|&$`<>\\r\\n]", count: 0 }],
    rustNeedles: [
      { file: LAUNCH_RS, text: "';' | '|' | '&'", count: 0 },
      // 起会话的渲染住后端 `launch_render/mod.rs` ⇒ 私有那份最可能长回来的地方跟着挪。
      { file: "src/backend/control/sessions/launch/launch_render/mod.rs", text: "'-' | '_' | '.' | ' '", count: 0 },
      { file: "src/backend/control/sessions/launch/ccm/plan.rs", text: "free_text_ok(&o.launcher)", count: 0 },
    ],
  },
  J4: {
    what: "POSIX 单引号 ＋ 账号那几条要在终端里跑的命令串",
    // 今天终端里唯一要跑的账号命令是登录那一行：后端出（帧命令 `accounts-login-cmd`，
    //   `src/backend/accounts/manage/wire.rs::login_line`，值过唯一的 quote），界面原样交给开终端那一步 —— TS 零拼 shell 串。
    //   那时的 `sq` · 命令构造器 · 快照路径那道 `validatePathArg` 一起删；账号名的即时反馈读生成物（J18）。
    homes: ["shell-quote-core::posix_quote", "src/backend/accounts/manage/wire.rs::login_line"],
    status: "zero",
    defs: ["sq", "buildAcctIsoCmd", "validatePathArg"],
    // 〔LR2 合入〕`shell-quote.ts::posixQuote` 随 TS 兜底一族删了 ⇒ 挪进 gone。
    gone: ["posixQuote"],
    needles: [
      { text: "'\\\\''", count: 0 },
      { text: "--account '", count: 0 },
    ],
  },
  J5: {
    what: "session id 形状",
    // 唯一住址 `shell-quote-core::session_id_ok`（今天各处规则的交集）：
    //   调用方直呼这一条；monitor 载荷 `@ccm_sid` · 载荷线 `resumeSid` · `ccm …` 调用行 · 本机拉起 ·
    //   分叉 id，后端 ccm argv 都调它。
    //   TS：`isValidSessionId` 与只剩那一格的 `validateLocalLaunch` 删。
    homes: ["shell-quote-core::session_id_ok"],
    status: "zero",
    defs: ["isValidSessionId", "validateLocalLaunch"],
    needles: [{ text: "[A-Za-z0-9_-]{0,127}", count: 0 }],
  },
  J6: {
    what: "tmux 会话名形状",
    // 唯一一份进 `gate-core`：**新建**（本工具铸的名，`§47` ①）· **已有会话**（attach / 送进已在的，
    //   `§47` ②：拒绝集 ＋ 非空，寻址恒 `=<名>:`）。monitor 载荷外层（`payload.rs::check`）· `ccm …` 调用行 · 后端
    //   `ccm/plan.rs::validate_tmux_name`（成只管「说哪一句」的薄壳）都调它；TS 两个谓词与两处内联式子删。
    // 共享 crate `gate-core` 收成后端模块 `control/sessions/terminals/gate_rules.rs`（monitor 那一侧的门删了）⇒ homes 换成路径形。
    homes: ["src/backend/control/sessions/terminals/gate_rules.rs::new_tmux_name_issue", "src/backend/control/sessions/terminals/gate_rules.rs::existing_tmux_name_issue"],
    status: "zero",
    // §34 Gate 1「只拒空」也在本行：目标都是已有会话 ⇒ 判定就是 `existing_tmux_name_issue`；界面零（空目标原样交给后端，后端入口拒）。
    defs: ["isValidTmuxName", "isValidNewTmuxName", "rejectEmptyTarget"],
    needles: [
      { text: "/^[A-Za-z0-9_][A-Za-z0-9_-]*$/", count: 0 },
      { text: "[*?=]", count: 0 },
    ],
    // 禁字集字面量只住 gate-core 一处；后端 plan.rs 那份自己的不许长回来。
    rustNeedles: [
      { file: "src/backend/control/sessions/terminals/gate_rules.rs", text: '"*?.:="', count: 1 },
      { file: "src/backend/control/sessions/launch/ccm/plan.rs", text: '"*?.:="', count: 0 },
      // monitor `tmux.rs` 那一格（Gate 1 调 gate-core 恰一处 · 私有谓词不许长回来）随整份文件删了：
      //   monitor 不依赖后端 crate，够不到门；送键与杀只收后端门发的令牌（`control/sessions/terminals/gate.rs`）。
    ],
  },
  J7: {
    what: "tmux 名派生 ＋ 撞名避让",
    // 翻 `zero`：派生（`name_segment` → `<段>-cc` / `<段>-fork-cc`）＋ 避让只在后端，
    //   起会话时那台自己铸（`control/sessions/launch/ccm/mod.rs::terminal_name_mint_with`，按那台的会话快照避让）；
    //   界面不要名字（`session-open` 回落在哪个会话）。TS 那份（`remote-launch.ts` 整份 · `shell-quote.ts::tmuxNameSegment` ·
    //   `fork-launch.ts::forkTmuxName`）删。
    homes: [
      "src/backend/control/sessions/launch/ccm/plan.rs::derive_tmux_name",
      "src/backend/control/sessions/launch/ccm/plan.rs::fork_tmux_base",
      "src/backend/control/sessions/launch/ccm/plan.rs::next_free_name",
    ],
    status: "zero",
    defs: ["tmuxNameSegment", "deriveTmuxName", "mintTmuxName", "mintSessionTmuxName", "forkTmuxName"],
    needles: [
      { text: "session-cc", count: 0 },
      { text: "-fork-cc", count: 0 },
    ],
  },
  J9: {
    what: "上游 base URL 能不能用（形状 ＋ 协议闭集 ＋ 明文只许回环）",
    // 三截（写口 creds-core 形状关 · 中转 `relay::base_of` · 装表的回环判定）收成一份进新 crate
    //   `upstream-url-core`。界面不判：新建账号表单与改 key 那格把原样打的字交那台后端（`accounts-add` 预演 · `apikey-key-set`），
    //   只画它拒的那一句（读生成物的那一层薄壳与生成物里那张式子表都删了）。
    homes: ["upstream-url-core::usable", "upstream-url-core::parse", "upstream-url-core::upstream_is_loopback"],
    status: "zero",
    defs: ["checkBaseUrl", "baseUrlSaid", "baseUrlIssue", "BASE_URL_ISSUE_PATTERNS"],
    needles: [
      { text: "new URL(s)", count: 0, file: "src/frontend/ui/features/accounts/settings/account-new-form.ts" },
      { text: "127(\\.\\d{1,3}){3}", count: 0 },
    ],
    rustGone: ["src/comms/outward/upstream.rs::host_is_loopback", "src/common/creds-core/src/store.rs::check_base_url_shape"],
    // 中转那份不许再有自己的协议表 / 回环判定。
    rustNeedles: [
      { file: "src/comms/outward/upstream.rs", text: '("https", true)', count: 0 },
      { file: "src/comms/outward/upstream.rs", text: "is_loopback()", count: 0 },
    ],
  },
  J10: {
    what: "用户角色记录是谁说的（人 · CLI 注入 · agent 来话 · 后台通知 · 斜杠命令 · `!` 输入输出 · 压缩摘要 · 中断标记……）",
    // 规则一份住适配层 `user_text`；后端读者（搜索 · 历史摘录 · 大纲 · 骨架索引）经注册表 `agents::user_text_of` 够它。
    //   前端：后端解析 user 记录与排队消息时填 `userText`（`speaker` ＋ 要显示的 `text`），渲染 / 排队消息建卡 /
    //   compact 检测 / 估高只读成品；TS 那几份认标签的（注入噪声 · 排队消息 · 斜杠 · bash · compact 前缀）都删了。
    homes: ["src/backend/agents/claudecode/text.rs::user_text"],
    status: "zero",
    defs: ["stripInternalNoise", "isQueuedUserSpeech", "parseSlashCommand", "parseBashInput", "parseBashOutput", "isCompactSummary"],
    needles: [
      { text: "Request interrupted by user", count: 0 },
      { text: "<task-notification", count: 0 },
      { text: "<agent-message", count: 0 },
      { text: "<command-name>", count: 0 },
      { text: "<bash-", count: 0 },
      { text: "This session is being continued", count: 0 },
    ],
  },
  J11: {
    what: "文案表取文 ＋ 插值",
    homes: ["copy-core::copy_text"],
    // 认可的双读口：登记为镜像 ＋ 插值对拍（只对拍合法插值）。
    //   两侧有意不同的几形（缺键 TS 抛 / Rust 回 `` · 参数对不上）照现状登记在金样 `_differences`。
    // 「值里含别的占位符」那一形不再不同：Rust 读口改成单趟（值不再被扫），金样 `cases` 多一条钉它。
    status: "mirror",
    defs: ["copyText"],
    needles: [],
    parity: {
      via: "tests/__fixtures__/copy-interpolation.golden.json",
      tests: ["tests/common/copy-core/lib_tests.rs", "tests/copy/copy-table.vitest.ts"],
    },
    why: "「前端读口 `copy-table.ts::copyText`；Rust 读口只有一份实现 `copy-core::copy_text`」—— 设计明写两个读口",
  },
  J12: {
    what: "cc-bus agent id 形状",
    // 唯一一份进共享 crate（`shell_quote_core::bus_id_ok`，规则逐字不变）：
    //   后端 `bus-inbox` 入口
    //   在交给 `cc-bus log` 之前判（拒码 `bad_id`）。界面那一份（发 / 查在线）删了，界面也不发信了；
    //   `INVARIANTS §47` 那两格改写成「后端交给 cc-bus 之前」（报用户，用户可推翻）。
    homes: ["shell-quote-core::bus_id_ok"],
    status: "zero",
    defs: ["isValidBusId", "refuseBadId"],
    needles: [{ text: "/^[A-Za-z0-9_][A-Za-z0-9_-]*$/", count: 0, file: "src/frontend/ui/features/bus/cc-bus-control.ts" }],
    // 后端入口接的是共享那一个，没有自己再写一份字符集。
    rustNeedles: [
      { file: "src/backend/control/bus/mod.rs", text: "shell_quote_core::bus_id_ok(v)", count: 1 },
    ],
  },
  J13: {
    what: "一次失败能否证明一个字节没发出",
    homes: ["src/comms/inward/backend_route.rs::route_call_error"],
    // 界面那一份（`provablyNotSent`）随它唯一的调用方「就地 resume」一起删了 ⇒ mirror → zero。
    status: "zero",
    defs: ["provablyNotSent"],
    needles: [],
  },
  J14: {
    what: "中转钥匙文件的相对路径",
    homes: ["relay-route-core::KEY_FILE_REL"],
    // 〔LR2 合入〕`launch-render-fallback.ts` 整份删了 ⇒ open → zero。
    status: "zero",
    defs: ["RELAY_KEY_FILE_REL"],
    needles: [],
  },
  J15: {
    what: "全文搜索条数上限 ＋ 多机合并排序",
    // 翻 `zero`：界面只问本机后端 `history-search-merge`，它自己问到各台（各台常驻索引保热）、合并排序再答
    //   （`face_core::search::merge` → `face_core::column::sort_by_recency`，手机核心合几台也调这一份）；前端 `mergeSearchResults` 删。
    //   条数上限：界面不交 `limit` ⇒ 每台用 `search_rules::DEFAULT_LIMIT`（`history.ts` 那份 300 的副本删了）。
    // 通用口径住 `history/search_rules.rs`（`DEFAULT_LIMIT` 与收 limit 的 `clamp_limit` 同一份文件；住址格只认 `fn`）；
    //   最近优先那一条排法与几台并一列住 `face-core/src/column.rs`（`merge_by` 是拼起来照 `sort_by_recency` 排；历史页 · 手机会话屏同一份），
    //   合并写结果头那一句住 `face-core/src/search.rs`；线上形那一份（`cmd-wire/src/sessions/history/search.rs`）只留类型。
    homes: [
      "face-core::sort_by_recency",
      "face-core::merge_by",
      "face-core::merge",
      "src/backend/history/search_rules.rs::clamp_limit",
    ],
    status: "zero",
    // 多机合并排序只许一份：线上形那一份（只留类型）不许再长出排序。
    rustGone: ["src/common/cmd-wire/src/sessions/history/search.rs::sort_by_recency"],
    defs: ["mergeSearchResults"],
    needles: [
      { text: "limit: 300", count: 0, file: "src/frontend/ui/features/sessions/history/views/history.ts" },
      { text: "b.updatedAt - a.updatedAt", count: 0 },
    ],
  },
  J17: {
    what: "模型名能不能交出去（`ANTHROPIC_MODEL` · `--model`）",
    // 唯一住址 `shell-quote-core::model_name_ok`；monitor 载荷 `ExportModel` · `ccm …` 的 `--model` · 后端 ccm argv ·
    //   那台的偏好写口（`prefs-set` 的每号模型）调它。界面不判（每号模型改问那台以后写入点那一句也没了），生成物里那一段删。
    homes: ["shell-quote-core::model_name_ok"],
    status: "zero",
    defs: ["isValidModelName", "modelNameOk"],
    needles: [{ text: "[A-Za-z0-9._-]{1,128}", count: 0 }],
  },
  J18: {
    what: "账号名（`--account <名>`）",
    // Rust 侧接上：`ccm …` 的 `--account` · 后端 ccm argv（此前只靠 quote ＋ 名单成员检查）。
    homes: ["shell-quote-core::account_name_ok"],
    // 界面不判：新建账号表单 · 启用多账号那张卡片把原样打的字交那台后端预演（`accounts-add` / `accounts-init` 带 `dryRun`），
    //   只画它拒的那一句。旧的手写规则放行 `.` 与 33–64 位，两根指纹钉它不许回来。
    status: "zero",
    defs: ["validateAcctName", "accountNameOk", "ACCOUNT_NAME_PATTERN"],
    needles: [
      { text: "name.length > 64", count: 0 },
      { text: 'name.startsWith(".")', count: 0 },
    ],
  },
  J19: {
    what: "工具词表：哪些工具名算「展开 = 子会话」（agent 工具）· 哪个工具名画成哪一种卡 · tmux 前台命令哪几个算 agent 的会话",
    // 两个 Rust 住址（后端 `observe/recognize/facts.rs` 喂会话事实 · monitor `adapter.rs` 喂渲染 agent 卡）
    //   收成一份进新立的共享 crate `agent-tools-core`（两半编译期不许互咬 ——
    //   共享 crate 是唯一合法的形；现有 core 没有一个的身份是「工具词表」）。
    //   两边都成它的别名，异源对拍（后端常量 == 生成物里 claude 那一行）随之退役。
    //   〔判定只在后端〕界面不再按工具名判（卡型随 assistant 记录的 `toolCards` 带来、tmux 那一格由后端认窗格时判
    //   的 `agent`）⇒ 那几张词表连同 `agent-tools-core` 收进后端适配层 `agents/claudecode/cards.rs`，翻 `zero`：
    //   TS 那几个按生成物求值的薄壳（`isAgentTool` · `isInteractiveTool` · `isDiffTool` · `isClaudeTmuxCommand` · `defaultModeForTool`）删了。
    homes: ["src/backend/agents/claudecode/cards.rs::tool_card"],
    status: "zero",
    defs: ["isAgentTool", "isInteractiveTool", "isDiffTool", "isClaudeTmuxCommand", "defaultModeForTool"],
    needles: [
      { text: 'new Set(["Agent", "Task"])', count: 0 },
      { text: "agentTools", count: 0 },
      { text: "livenessProcessNames", count: 0 },
    ],
    rustGone: ["src/backend/observe/recognize/facts.rs::is_agent_tool"],
    rustNeedles: [
      { file: "src/backend/observe/recognize/facts.rs", text: '&["Agent", "Task"]', count: 0 },
      // monitor `adapter.rs` 那一行摘了：那份文件随 monitor 的适配表整删（起会话事实只住后端适配层）。
      { file: "src/backend/agents/claudecode/cards.rs", text: '&["Agent", "Task"]', count: 1 },
    ],
  },
  J16: {
    what: "账号种类的取值集",
    homes: ["acct-core::AUTH_KINDS"],
    // `AuthKind` 类型读生成物（`acct_core::AUTH_KINDS` 现生成）；手写字面量两形钉零。
    status: "generated",
    defs: [],
    gone: ["AUTH_KINDS"],
    needles: [
      { text: '"subscription", "api-key"', count: 0 },
      { text: '"subscription" | "api-key"', count: 0 },
    ],
    gen: {
      file: "src/frontend/ui/generated/judgment-rules.ts",
      exports: ["AUTH_KINDS", "AuthKind"],
      importers: ["src/frontend/ui/features/accounts/accounts.ts"],
    },
    parity: {
      via: "tests/__fixtures__/accounts.golden.json",
      tests: ["tests/backend/accounts/manage/library_tests.rs"],
    },
  },
  J20: {
    what: "中转进门请求的 Host 头是不是回环字面量（防 DNS 重绑）",
    // 与 J9 里上游那条回环判定是两个判定：这里只认三个字面量是设计，改名说清、分两行登记，不许并。
    homes: ["src/comms/outward/door.rs::host_header_is_loopback_literal"],
    status: "zero",
    defs: [],
    needles: [],
    rustGone: ["src/comms/outward/door.rs::host_is_loopback"],
  },
  J21: {
    what: "后端健康读数落哪一档（无记录 / 没崩过 / 崩过）、每一档给界面什么",
    // 判准是「账上一条记录都没有」不是 `crashed === 0`。原来两份：
    //   TS `backend-policy.ts::describeBackendHealth` ＋ `describeHealthDetail`（界面）与 monitor `backend_policy.rs::describe_health`
    //   （同逻辑，只有测试读）。收成后端一份 `health_face`：`backend_status` 交成品（状态 ＋ 一句 ＋ ⓘ ＋ [详情]），
    //   界面照壳导出的 `HealthFace` 类型只排版、不判。TS 那两个判定 · 取文口 · 缺格当无记录的
    //   `readHealth` 一起删；Rust 那份并进来（`rustGone`）。形状两侧同读金样 `tests/__fixtures__/backend-health.golden.json`。
    homes: ["src/frontend/shell/src/backend_policy.rs::health_face"],
    status: "zero",
    defs: ["describeBackendHealth", "describeHealthDetail", "healthCrashed", "readHealth"],
    needles: [
      { text: "seen === 0", count: 0 },
      { text: "crashed === 0", count: 0 },
    ],
    rustGone: ["src/frontend/shell/src/backend_policy.rs::describe_health"],
  },
  J22: {
    what: "因对方版本说不成的两个码（版本旧 / 回的认不出）各取哪一句、本机怎么称呼",
    // 版本旧那一句只有 Rust 写（monitor 交在 `ChanError.message`）。回的认不出是界面解码失败时自己才知道的事：
    //   界面 `chan-caller.ts::unreadableSaid` 只是取表里那一把键（`peerVersion.said.unreadable`）填成品的 `name`，不是第二份规则 ⇒ 不算孪生。
    // 那台离线那一句（`copy-core::offline`）也住这一族：通道不再写它，桌面 · 手机 · 窗口照抄。
    homes: ["copy-core::backend_old", "copy-core::reply_unreadable", "copy-core::local_machine", "copy-core::peer_machine", "copy-core::offline", "copy-core::machine_word"],
    status: "zero",
    defs: [],
    gone: ["peerVersionSaid"],
    needles: [],
    // 后端称呼本机只经 `copy-core::machine_word` / `local_machine`，不自取那把键（只认键名本身：换行写开的 `copy_text(` 也抓得到）。
    rustNeedles: [{ file: "src/backend/", text: '"detail.label.local"', count: 0 }],
  },
  J23: {
    what: "自 1970-01-01 起第几天 ⇒ 公历年月日",
    homes: ["copy-core::civil_from_days"],
    // 删的是界面额度悬停卡排时刻那一份（`quota-lines.ts::civil` ＋ `fmtAt`，那份文件后来整个删了）：时刻的字改由后端出口写好（回包里每个时刻旁边那一格 `…Text`），界面照抄。
    status: "zero",
    defs: ["civil", "fmtAt"],
    needles: [
      { text: "719_468", count: 0 },
      { text: "getTimezoneOffset", count: 0 },
    ],
  },
  J24: {
    what: "时长 ⇒ 给人看的一格（表里只放 {dur}）",
    homes: ["copy-core::format_duration", "copy-core::format_elapsed"],
    // 界面那一份 `duration-format.ts::formatDuration` 删了（已等多久改用短时长，它没了读者）：长写法只在核心写，界面照抄。
    status: "zero",
    defs: ["formatDuration"],
    needles: [],
  },
  J25: {
    what: "一个时刻写成给人看的字（记录卡 · 轮次起止 · 子运行开始 · 分叉那一轮 · 终端快照 · 历史页分段 / 行尾 / 时间段 · 会话内查找的时刻）",
    // 后端按那台本地钟写好（记录的 `timeText` · 轮次的 `startText` ·子运行的 `started_text` · 分叉的 `startText` ·
    //   终端快照的 `captured_at_text` · 历史清单行的 `atText`/`sectionText`/`spanText` · 搜索合并行的 `atText`/`spanText` · 查找命中头一行 `meta` 里的时刻），界面照抄。
    //   删的是 `format.ts::formatTimestampShort` · `views/history-time.ts` 整份 · 终端页 / 起会话框各自那一个钟面换算。
    // 钟面 `HH:MM` 那一格另立一行（J30）。
    homes: [
      "src/backend/common/time.rs::hms",
      "src/backend/common/time.rs::row_time",
      "src/backend/common/time.rs::section_text",
      "src/backend/common/time.rs::span_text",
      "src/backend/common/time.rs::hit_time",
    ],
    status: "zero",
    defs: ["formatTimestampShort", "rowTime", "sectionKey", "sectionLabel", "spanText", "hitTime"],
    needles: [{ text: "getSeconds", count: 0 }],
  },
  J27: {
    what: "复制详情出去的整段：一件（那一句 ＋ 下面原样接详情；详情空白 ⇒ 只剩那一句）· 一行汇总底下几件（合流 ×N · 文件窗口进度那一行）",
    homes: ["copy-core::one", "copy-core::many"],
    // 认可的双读口：界面拼［复制详情］复制出去的那一段（`detailMany` 只被同一文件的 `detailBody` 调，合流那一支），
    //   后端拼 CLI `--text` 失败那一形、文件窗口拼进度行的段，排法一条规则，各对同一份金样。
    status: "mirror",
    defs: ["detailBody", "detailMany"],
    needles: [],
    parity: {
      via: "tests/__fixtures__/detail-many.golden.json",
      tests: ["tests/common/copy-core/detail_tests.rs", "tests/frontend/ui/kit/detail.vitest.ts"],
    },
    why: "复制详情条带「首行永远就是屏上那句」—— CLI 面的失败给人看那一形与界面复制出去的那一段是同一段字",
  },
  J28: {
    what: "短时长（N5：45s · 6m · 1h50m · 3d）与距今（+12m）⇒ 会走的钟那一截 · 已等多久 · 到重置还有多久",
    homes: ["copy-core::short_duration", "copy-core::rel_duration", "copy-core::clock"],
    // 认可的双读口（与 J24 同理）：核心写静态的那一刻填一次（`…Text` · `…RelText`），桌面会走的钟只留这一个读口（`duration-format.ts`），
    //   手机经 JNI 调核心那一份；界面别处自己拼时长由出口扫描判据（`exit-judgment-scan.vitest.ts` 的 `durUnit`）钉着。
    status: "mirror",
    defs: ["fmtDur", "clockNow"],
    needles: [],
    parity: {
      via: "tests/__fixtures__/short-duration.golden.json",
      tests: ["tests/common/copy-core/lib_tests.rs", "tests/copy/short-duration.vitest.ts"],
    },
    why: "ARCHITECTURE §2.9「会走的钟」：桌面秒级走的那几处只留一个时长读口，与 Rust 那一份对同一份金样",
  },
  J30: {
    what: "钟面 `HH:MM`（核心写所有「几点」那一处）",
    homes: ["src/backend/common/time.rs::hm"],
    // 界面那一个读口（状态栏提示是几点出的，`clock-face.ts`）随「状态栏提示不写几点」删了：界面里没有钟面换算。
    status: "zero",
    defs: ["clockFace", "clockFaceHere"],
    needles: [
      { text: "getHours", count: 0 },
      { text: "getMinutes", count: 0 },
    ],
  },
  J31: {
    what: "大小（字节 ⇒ 给人看的一格：B · KB · MB · GB · TB，一位小数）",
    homes: ["copy-core::size_text"],
    // 后端 · 壳 · 文件窗口写大小都调核心这一处；记录的工具结果块带写好的 `sizeText`，界面照抄（`format.ts::sizeText` 删了）。
    status: "zero",
    defs: ["sizeText"],
    gone: ["formatBytes"],
    needles: [],
  },
  J32: {
    what: "计数（几个字 · 几条 ⇒ 给人看的一格：每三位一个逗号）",
    homes: ["copy-core::count_text"],
    // 成品里的计数核心写好（压缩摘要的字数）；界面那一个读口（`format.ts::countText`，终端输入框现数）随「输入框不写字数」删了。
    status: "zero",
    defs: ["countText"],
    needles: [],
  },
  J33: {
    what: "这台本来那一份登录（不设配置目录）的号名 / 路由段是哪个",
    // 账号库清单里写它的名字、上游选择在 `/t/` 路由里写它的账号段、号名的字认它 —— 三处不各写一个 `"0"`
    //   （`accounts/manage/model.rs` · `relay/endpoint.rs` · `quota/name_words.rs`）。账号域的两半互不引用，
    //   所以住共享 crate：三处都引它。
    homes: ["acct-core::BARE_ACCOUNT"],
    status: "zero",
    defs: [],
    needles: [],
    rustNeedles: [
      // `model.rs` 那一份旧名进了 retired-names，全仓那张网看着它，这里不再另钉一根针。
      { file: "src/backend/accounts/relay/endpoint.rs", text: 'BASE_ACCOUNT_SEGMENT: &str = "0"', count: 0 },
      { file: "src/backend/accounts/quota/name_words.rs", text: '&str = "0"', count: 0 },
    ],
  },
  J34: {
    what: "哪些号能当换号 · 加号的候选（起会话时没说是哪个号的 `_` 不是）",
    // 界面三处（账号面板的轮换那一块 · 现在就换 · 设置页轮换的「＋ 加号…」）不各把额度账与没出过数的号拼起来、自己滤 `_`：
    //   `quota-read` 回包写 `candidates`，会话那一份调同一个判断；界面只照抄。
    homes: ["src/backend/accounts/quota/name_words.rs::is_candidate"],
    status: "zero",
    defs: [],
    needles: [
      { text: 'x.account !== "_"', count: 0 },
      { text: "...(quota?.unseen ?? [])", count: 0 },
      { text: "...q.unseen]", count: 0 },
    ],
    rustNeedles: [
      { file: "src/backend/faces/accounts/rotation/rotation_face.rs", text: "r.account != crate::accounts::quota::name_words::HOME_ACCOUNT", count: 0 },
    ],
  },
  J35: {
    what: "一个号画哪一格号色（`--acct-c0..c7`）",
    // 界面不按名字哈希（FNV-1a % 8 会让 team 与 lab 撞同一格）。⇒ 号色是账号库里的事实：加号时后端分第一个空格、存进清单，
    //   旧号由常驻那一个补一次；8 格用满才按哈希兜底，哈希只住后端这一处。界面只画 `accounts-list` 每号的 `color`。
    homes: ["src/backend/accounts/manage/model.rs::color_fallback"],
    status: "zero",
    defs: [],
    gone: ["accountColorSlot"],
    needles: [
      { text: "0x811c9dc5", count: 0 },
      { text: "0x01000193", count: 0 },
    ],
  },
  J36: {
    what: "这一趟问的是不是本机（本机 ＝ 具名的 `\"<local>\"`，不是「没说」）",
    // 类型的家从 `comms-inward` 挪进契约 crate `cmd-wire`（`Machine`，第 8 批）；界面那一侧是 `ipc/origin.ts` 的两个判法。
    //   哨兵值：界面的 `LOCAL` 出自生成物 `generated/judgment-rules.ts`，与 `cmd_wire::LOCAL` 逐字节相等由 `origin_tests.rs` 钉；
    //   两个判法只是拿它比一下的薄壳（`origin === LOCAL`），读生成物的只有 `origin.ts` 一份。
    homes: ["cmd-wire::LOCAL", "cmd-wire::is_local", "cmd-wire::is_remote"],
    status: "generated",
    defs: ["isLocalOrigin", "isRemoteOrigin"],
    needles: [],
    gen: {
      file: "src/frontend/ui/generated/judgment-rules.ts",
      exports: ["LOCAL"],
      importers: ["src/frontend/ui/ipc/origin.ts"],
    },
    parity: {
      via: "src/frontend/ui/generated/judgment-rules.ts",
      tests: ["tests/comms/inward/origin_tests.rs"],
    },
  },
  J37: {
    what: "每台机器此刻是什么样 · 名字旁那个词 · 问题行那一句 · 给哪几颗修法",
    // 各台（含本机）在后端收事实、照「态 ⇒ 字」那几张表出成品（本机后端跑它、手机 mobcore 跑同一份）；本机后端没起来时
    //   壳只说它起没起来（`LocalBackend`，不是成品）。界面只按那一态挑样子，字照成品的 `word` · `said` · `fixes[].label`。
    //   壳里不造成品（`local_backend_host_tests.rs` 钉）。
    homes: [
      "src/backend/deploy/machine.rs::product",
      "copy-core::word",
      "copy-core::said",
      "src/backend/deploy/machine.rs::fixes",
      "src/backend/deploy/machine.rs::offline",
    ],
    status: "zero",
    defs: ["downSaid", "fixLabel"],
    needles: [
      { text: 'copyText("machineState.down.', count: 0 },
      { text: 'copyText("machineState.problem.', count: 0 },
    ],
  },
  J39: {
    what: "机器键能不能当名字给人看（那台的成品还没到时 `machineName` 照它挑：键本身 · 机器不明）",
    // 名字的来处只有那台的成品（`name`）；不能当名字的键（哨兵）住契约 crate，现生成进 `judgment-rules.ts`，界面不另写一份。
    homes: ["cmd-wire::KEYS_NOT_NAMES"],
    status: "generated",
    defs: [],
    gone: ["KEYS_NOT_NAMES"],
    needles: [],
    gen: {
      file: "src/frontend/ui/generated/judgment-rules.ts",
      exports: ["KEYS_NOT_NAMES"],
      importers: ["src/frontend/ui/ipc/chan-caller.ts"],
    },
    parity: {
      via: "src/frontend/ui/generated/judgment-rules.ts",
      tests: ["tests/frontend/shell/payload_judgment_rules.rs", "tests/frontend/ui/machine-feed.vitest.ts"],
    },
  },
  J38: {
    what: "那台握手时说做不到的一个码 ⇒ 说成哪一句（置灰 · 测试连接那一格的「做不到的那几类」）",
    // 置灰那一句由壳随能力事实交来，测试连接那几类由后端答复带来 ⇒ 界面那一份删了。
    homes: ["copy-core::unavailable"],
    status: "zero",
    defs: ["unavailableReason"],
    needles: [],
  },
  J29: {
    what: "这个号能不能选 · 这台的默认号是谁（标了的第一个，没标 ⇒ 第一个）",
    homes: ["acct-core::account_selectable", "acct-core::effective_default"],
    // 默认号与可选只判一处（命令行 · 起会话 · 界面三处各判时口径不一：有的只认标了的，有的回落第一个）：
    //   清单成品逐号写 `selectable`、`meta` 写 `effectiveDefault`，起会话与界面只读；命令行调同一个函数。金样 `tests/__fixtures__/account-default.golden.json`。
    status: "zero",
    defs: ["isSelectable", "effectiveDefault", "currentWorkingAccount"],
    needles: [
      { text: ".find((a) => a.isDefault) ??", count: 0 },
      { text: 'a.mode === "isolated" && a.authReady', count: 0 },
    ],
    rustGone: ["src/backend/control/sessions/launch/ccm/plan.rs::default_name"],
    rustNeedles: [{ file: "src/backend/control/sessions/launch/launch_account.rs", text: '.find(|a| a.is_default)', count: 0 }],
  },
  J40: {
    what: "Markdown 怎么解析成块树 · 长正文在哪分段 · 代码高亮成哪一类 · 工具结果剥行号前缀 · 计划格引用插在树上哪",
    // 唯一的家是后端链的判定类 crate `md-core`（线上形 `cmd_wire::sessions::record::md::Doc` · `SegHl`）；界面只照树排（`md-view.ts`），没有解析器。
    homes: [
      "md-core::parse",
      "md-core::segment",
      "md-core::seg",
      "md-core::tool_result",
      "md-core::ref_text",
      "md-core::with_refs",
      "md-core::parse_marked",
    ],
    status: "zero",
    defs: ["renderMarkdown", "stripLineNumberPrefix"],
    needles: [],
  },
  J41: {
    what: "一批会话做完 ⇒ 那一句 · 逐条明细 · 复制详情",
    // 唯一的家是 `batch-core::sessions`：`sessions-batch` · `terminals-end` 的回包由本机后端合好，界面照摆。
    homes: ["batch-core::sessions_reply", "batch-core::summary_of"],
    status: "zero",
    defs: [],
    gone: ["sayRows", "batchHead", "sayBatch", "sayEnded"],
    needles: [],
  },
  J42: {
    what: "一段话截成给人看的一截：截断加省略号 · 首个非空行 · 压空白",
    // 唯一的家是 `copy-core` 的 `text` 模块（按字留 N 个、截了接一个「…」）；后端写好成品那一截（思考那一行 `preview` · 结果首行 · 摘录 · 原话），界面照抄。
    //   Rust 侧零手写由 `tests/backend/common/text_home_guard.rs` 钉。
    homes: ["copy-core::clip", "copy-core::clip_flat", "copy-core::first_line", "copy-core::collapse_ws"],
    status: "open",
    defs: ["firstLineOf"],
    needles: [],
    owner: "排队那一行（`queue-row.ts`）",
    why: "排队那一行的头还在界面截：待发那几句只在这一端（还没送到那台），没有后端写好的那一行；名单里那台写好的那几句改照抄之后删 `firstLineOf`",
  },
  J43: {
    what: "平台原语只一个家：目录锁 · 只给本人的目录 · 自家状态的原子写 · /proc/<pid>/stat 怎么切 · Windows 进程表 · CREATE_NO_WINDOW",
    // 唯一的家是 `platform-core`；后端 `platform/` 与壳 `platform/` 只留造那一句的一层。
    //   全量的「本包之外零份」由 `tests/common/platform-core/single_home_tests.rs` 钉；这里登记并家之后不许长回来的那几个旧名。
    homes: ["platform-core::hold", "platform-core::try_hold", "platform-core::private_dir", "platform-core::private_dir_all", "platform-core::write_atomic", "life-core::parse_stat", "platform-core::processes"],
    status: "zero",
    defs: [],
    needles: [],
    rustGone: [
      "src/frontend/shell/src/platform/fs.rs::dir_lock_name",
      "src/backend/platform/lock.rs::mutex_name",
      "src/backend/platform/linux_tables.rs::parse_stat",
      "src/devsched/node/src/procs.rs::parse_stat",
      "src/backend/platform/proc.rs::parse_tty_nr_from_stat",
      "src/common/host-core/src/atomic.rs::atomic_replace_path",
      "src/frontend/shell/src/platform/own_fs.rs::write_atomic",
    ],
    rustNeedles: [
      { file: "src/frontend/shell/src/platform/pid.rs", text: "rfind(')')", count: 0 },
      { file: "src/backend/platform/child.rs", text: "0x0800_0000", count: 0 },
      { file: "src/frontend/shell/src/platform/spawn.rs", text: "0x0800_0000", count: 0 },
    ],
  },
  J44: {
    what: "会话叫什么 · 整行标题怎么拼（项目 · ↳ · ⚙ · 名字；记录没读到 ⇒ 会话号头 8 位）",
    // 唯一的家是 `search_rules`：名字 `session_label`、整行 `session_line`（帧上 `NameFace.title`），界面照抄。
    homes: ["src/backend/history/search_rules.rs::session_line", "src/backend/history/search_rules.rs::session_label"],
    status: "zero",
    defs: [],
    gone: ["computeTitleFor", "titleParts", "fullTitle"],
    needles: [
      { text: "labelProject", count: 0 },
      { text: "↳ ", count: 0 },
    ],
    rustNeedles: [
      { file: "src/backend/history/search_rules.rs", text: "chars().take(8)", count: 1 },
      { file: "src/backend/history/session_hidden.rs", text: "chars().take(8)", count: 0 },
      { file: "src/backend/history/history_list.rs", text: "chars().take(8)", count: 0 },
      { file: "src/backend/faces/sessions/launch/sessions_batch_face.rs", text: "chars().take(8)", count: 0 },
    ],
  },
  J45: {
    what: "拉前 · 在终端里打开 · 看它的终端三样各自能不能、为什么不能",
    // 唯一的家是后端造脸那一处（`SessionCan` 的 front · attach · view 三格），界面只读 `face-can.ts` 的 frontBlocked · attachBlocked · viewBlocked。
    homes: ["src/backend/wire/mod.rs::no", "src/backend/wire/mod.rs::view_attach", "src/backend/wire/mod.rs::view_no"],
    status: "zero",
    defs: [],
    gone: ["isAttachable", "resolveRemoteTmuxItems", "resolveLocalTmuxItems", "terminalFrontAvailable", "canAttach", "frontWhy"],
    needles: [{ text: 'dot === "exited"', count: 0 }],
  },
  J46: {
    what: "分块传那一圈：一块多大 · 逐块送进那台暂存区 · 整份摘要 · 现造暂存键",
    // 唯一的家是 `chunk-core`：文件窗口 · 手机嵌的核心 · 本机后端（桌面附件草稿那一圈 `control/sessions/record/attach_upload.rs`）共用；界面只交名单（`attach-draft.ts`）。
    homes: ["chunk-core::stage", "chunk-core::CHUNK", "chunk-core::key_of"],
    status: "zero",
    defs: ["CHUNK"],
    needles: [{ text: '"files-stage-chunk"', count: 0 }],
  },
  J47: {
    what: "base64（RFC 4648 标准字母表、带补位）编 · 解",
    // 唯一的家是 `cmd_wire::b64`：后端 CLI 入参（`wire::b64` 只把解不开的那几种写成契约错那一句）· 出网口代理鉴权 · 壳的 PowerShell 编码命令都调它。
    //   字母表字面只此一处由 `b64-one-home.vitest.ts` 钉。
    homes: ["cmd-wire::b64_encode", "cmd-wire::b64_decode"],
    status: "zero",
    defs: [],
    needles: [],
    rustGone: ["src/comms/egress/tunnel.rs::base64", "src/frontend/shell/src/platform/terminal.rs::base64_encode"],
  },
  J48: {
    what: "xterm 键码：一下 ⇒ 送进终端的字节，与反过来",
    // 唯一的家是 `cmd_wire::keys` 那一张表：后端托管终端送键（`key_bytes` 只认 tmux 键名）· 手机经 JNI（`TermKeys`）都从它出。
    //   Kotlin 零键码表由 `xterm-keys-one-home.vitest.ts` 钉。
    homes: ["cmd-wire::presses_bytes", "cmd-wire::presses_of"],
    status: "zero",
    defs: [],
    needles: [],
  },
  J49: {
    what: "一趟 capture 的退出码（只有正常退出才有）",
    // 唯一的家是 `Captured::exit_code`：收尾那一格（`ended`）四种里只有 `Exited` 带码，各处要码都问它。
    homes: ["cmd-wire::exit_code"],
    status: "zero",
    defs: [],
    needles: [],
  },
  J50: {
    what: "字节 → 小写十六进制",
    // 唯一的家是 `cmd_wire::files::to_hex`（`{"b16"}` 那一形 · 暂存件的键与摘要）：后端经 `common::digest::to_hex` 转出去调它，
    //   摘要（`ContentDigest::finish`）与中转钥匙（`relay/key.rs` 的派生与铸）不再各写一份 `{b:02x}`。
    homes: ["cmd-wire::to_hex"],
    status: "zero",
    defs: [],
    needles: [],
    rustNeedles: [
      { file: "src/backend/common/digest.rs", text: ":02x}", count: 0 },
      { file: "src/backend/relay/key.rs", text: ":02x}", count: 0 },
    ],
  },
  J51: {
    what: "这颗点说在等人（待答请求 `asks` 与需手动 `needs-you` 都算）",
    // Rust 的家是 `cmd_wire::SessionDot::waits_for_human`（终端板照它判），哪几颗算住 `SessionDot::WAITING`；组头那一份手写
    //   （`face-core/src/groups.rs::counts_of` 原先把待答请求并进需手动那一颗）已收掉，下面 `rustNeedles` 钉住不长回来。
    //   界面那一份 `session-face.ts::waitsForHuman` 已删：哪几颗算在等人现生成进 `judgment-rules.ts`（`WAITING_DOTS`），
    //   标签页 · 状态一句 · 呼吸灯 · 历史行的徽标照它查，不另写一份。
    homes: ["cmd-wire::waits_for_human", "cmd-wire::WAITING"],
    status: "generated",
    defs: [],
    gone: ["waitsForHuman"],
    needles: [{ text: 'dot === "asks" || dot === "needs-you"', count: 0 }],
    rustNeedles: [
      { file: "src/common/face-core/src/groups.rs", text: "dot == SessionDot::NeedsYou && d == SessionDot::Asks", count: 0 },
    ],
    gen: {
      file: "src/frontend/ui/generated/judgment-rules.ts",
      exports: ["WAITING_DOTS"],
      importers: ["src/frontend/ui/features/sessions/session-face.ts", "src/frontend/ui/features/sessions/session-status.ts", "src/frontend/ui/features/sessions/history/views/history-rows.ts"],
    },
    parity: {
      via: "src/frontend/ui/generated/judgment-rules.ts",
      tests: ["tests/frontend/shell/payload_judgment_rules.rs"],
    },
  },
  J52: {
    what: "会话未读：数几条 · 写成字（0 不给 · 超 99 写「99+」）",
    // 数只在出那条会话行的那台后端的 watcher 里（每条连接一份），写成字只经 `SessionUnread::counted`；
    //   界面原先逐张建卡自己 `+= 1`、切 tab 自己清零，已删：tab 栏 · 格子监视照 `unread` 那一格的字摆。
    homes: ["cmd-wire::counted"],
    status: "zero",
    defs: [],
    needles: [
      { text: "unread += 1", count: 0 },
      { text: "unread = 0", count: 0 },
      { text: "cappedCount(tab.", count: 0 },
      { text: "cappedCount(s.unread", count: 0 },
    ],
  },
  J53: {
    what: "待发挂多久算过了寿命（＝ 主人记见过的编号多久；挂过的不照原编号重交）",
    // 数只住契约 crate（`cmd_wire::sessions::record::queue::SEEN_KEEP_MS`），后端去重照它记、现生成进 `judgment-rules.ts`（手机的 Kotlin 契约常量从这里生成）；
    //   界面原先自己写一份 `PENDING_LIFE_MS`，已删；待发的寿命如今由本机后端那张待发桌子判（`face_core::outbox`），界面一处都不读它。
    homes: ["cmd-wire::SEEN_KEEP_MS"],
    status: "generated",
    defs: [],
    gone: ["PENDING_LIFE_MS"],
    needles: [],
    gen: {
      file: "src/frontend/ui/generated/judgment-rules.ts",
      exports: ["SEEN_KEEP_MS"],
      importers: [],
    },
    parity: {
      via: "src/frontend/ui/generated/judgment-rules.ts",
      tests: ["tests/frontend/shell/payload_judgment_rules.rs"],
    },
  },
};

/** `NONE` = 登记时逐个读过规则、在 TS 生产段按规则搜过，没有孪生。 */
const NONE = "—" as const;
type Entry = JudgmentId | typeof NONE;

/**
 * ★ 人群：`*-core` 每个 crate 的全部 `pub` 项（`guard-core` 除外，见头注）。
 * 加一项要回答一句：TS 里有没有它的孪生？有 ⇒ 指向一条判定；没有 ⇒ `NONE`。
 */
const CORE_ITEMS: Record<string, Record<string, Entry>> = {
  "acct-core": {
    // 账号配置目录的全表（从 monitor `payload.rs` 与后端 `accounts_query.rs` 收进来）。
    CONFIG_DIR_SHELL_META: NONE,
    config_dir_char_unsafe: "J2",
    config_dir_ok: "J2",
    config_dir_posix_ok: "J2",
    apikey_account_id_of_dir: NONE,
    apikey_routed_subset: NONE,
    AUTH_KINDS: "J16",
    BARE_ACCOUNT: "J33",
    AUTH_KIND_API_KEY: NONE,
    auth_kind_from_manifest: "J1",
    AUTH_KIND_SUBSCRIPTION: NONE,
    auth_kind_with_apikey_table: NONE,
    auth_ready: "J1",
    account_selectable: "J29",
    effective_default: "J29",
    is_deceptive_char: "J2",
    // 账号清单的查法（A5-7）：后端与手机核心照它，界面不另判，没有孪生。
    route_id: NONE,
    is_api_key: NONE,
    by_name: NONE,
    named: NONE,
    with_bare_first: NONE,
  },
  // `agent-tools-core` 那一格删了：它收进后端适配层（`agents/claudecode/cards.rs`），不再是共享 crate。
  // `chan-core` 那一格删了：通道成了通信层 crate `comms-inward`（住 `src/comms/inward/`，不在 `src/common/` 的人群里）。
  // 帧命令两端对上的形状（第 8 批）：机器名 `Machine`（从 `comms-inward` 的 `Origin` 挪来）· typed 命令的形状指纹表。
  // 分块传那一圈（上传进暂存区 ＋ 整份摘要 · 下载逐块读回）：文件窗口 · 手机嵌的核心 · 本机后端（桌面附件草稿那一圈）共用，壳与界面零实现（J46）。
  "chunk-core": {
    CHUNK: "J46",
    key_of: "J46",
    new: NONE,
    sent: NONE,
    finish: NONE,
    put: NONE,
    stage: "J46",
    pull: NONE,
    pull_capped: NONE,
    // 多附件那一圈（`chunk_core::attach`，W79）：手机嵌的核心照它编排；界面（TS）不碰附件草稿，没有孪生。
    add: NONE,
    cards: NONE,
    close: NONE,
    cut: NONE,
    local: NONE,
    pump: NONE,
    ready: NONE,
    remove: NONE,
    restore: NONE,
    retry: NONE,
    settle: NONE,
    take: NONE,
    up: NONE,
    want: NONE,
    // 同时在途几块（`WINDOW`）与读长过上限那一格的码 · 那一句（`TooLarge::CODE` · `TooLarge::said`）：传块那一圈的两端（后端 · 文件窗口 · 手机核心）照它；
    //   界面不传块。`session-reads.ts` 认的 `"too_large"` 是帧应答整份超上限那一码（后端明拒），不是这一格的孪生。
    WINDOW: NONE,
    CODE: NONE,
    said: NONE,
  },
  // 一组一条命令的全过程与它的字：后端 · 文件窗口 · 手机嵌的核心照它；界面（TS）不做文件的一组，没有孪生。
  "batch-core": {
    BATCH_BUDGET: NONE,
    CMD_STOP: NONE,
    EXISTS: NONE,
    // 文件名拆「名 ＋ 扩展名」（保留两份的另起名 · 「复制为」的缺省名）；界面（TS）不给文件起名，没有孪生。
    split_ext: NONE,
    copy_body: NONE,
    text: NONE,
    of_cell: NONE,
    frac: NONE,
    answer_of: NONE,
    choices: NONE,
    whole: NONE,
    run: NONE,
    title_of: NONE,
    failed_lines: NONE,
    copy_details: NONE,
    retry_plan: NONE,
    undo_plan: NONE,
    cut_line: NONE,
    cut_left_line: NONE,
    conflict_meta: NONE,
    said_of: NONE,
    copy_req: NONE,
    sessions_reply: "J41",
    summary_of: "J41",
    // W28：两端各拼的那几样收进来（同名答法 · 保留两份起名 · 本机同名清单 · 删除与改权限一组 · 改权限框的字）；界面（TS）不做文件的一组，没有孪生。
    MINT_TRIES: NONE,
    answers_of: NONE,
    chmod_plan: NONE,
    chmod_title: NONE,
    delete_plan: NONE,
    keep_both_name: NONE,
    local_clashes: NONE,
    minted: NONE,
    mode_line: NONE,
    taken_as: NONE,
  },
  // 选中几项 ⇒ 能做什么：本机后端（桌面菜单成品）与手机嵌的核心照它判；界面（TS）不列文件，没有孪生。
  "pick-core": {
    label: NONE,
    groups_of: NONE,
    picked_kind: NONE,
    why_not_editable: NONE,
    blocked: NONE,
    // 「此刻那一台做不到」（离线 · 那台没有这条命令）⇒ 那一句：桌面窗口与手机核心都问它；界面不列文件，没有孪生。
    refused_here: NONE,
    // `files-ls` 原行 ⇒ 一行的事实：桌面窗口与手机核心同一个认法。
    of_ls: NONE,
    opens_as_dir: NONE,
    copyable: NONE,
    viewable: NONE,
    pick: NONE,
  },
  "cmd-wire": {
    // 两个语义位名（显示态 `slot` · 窗口键 · 策略设置与叫醒的 `w`）只住 `cmd_wire::accounts::quota`；后端生产段零字面量由 `quota_rows_tests::slot_names_live_only_in_cmd_wire` 钉。
    //   TS 没有同名常量；界面拿 `"5h"` 当键去取后端成品的那几处（`rot-board.ts` · `settings/accounts-section.ts`）随「界面照成品画」那几块收。
    SLOT_5H: NONE,
    SLOT_7D: NONE,
    // 那台没有常驻后端时那一码（`cmd_wire::phone::CALL_ABSENT`）：后端 `wire::listen` 照原名转出、face-core 判没答上那一句时引它；TS 侧没有孪生。
    CALL_ABSENT: NONE,
    // 应答那一行后跟着的体装进应答帧（`with_body`）：只在 Rust，TS 没有对应的一份。
    with_body: NONE,
    // 活卡的变化那一处（`cmd_wire::live::LiveChange::at`，类型从 face-core 挪来）：界面照画，TS 侧没有孪生。
    at: NONE,
    // 往那台搬字节假定的保底速率（`cmd_wire::files::RELAY_FLOOR_BPS`，只在 cmd-wire 一处定义）：壳分页读一大份（`frame_query`）与文件窗口存大文本 · 拉图（`writeops::by_bytes`）的期限共用它；TS 侧没有孪生。
    RELAY_FLOOR_BPS: NONE,
    // 菜单成品里那一件那一行（`cmd_wire::files::DeskMenu::act`）：文件窗口照它读灰不灰 · 字；界面不碰文件菜单，TS 侧没有孪生。
    act: NONE,
    // 接常驻后端那一句拒绝的原因词（客户端照它判、后端照它写）只住 `cmd_wire::attach`；TS 不读 ⇒ NONE。
    REFUSE_ABSENT: NONE,
    REFUSE_MALFORMED: NONE,
    REFUSE_UNREACHABLE: NONE,
    // 隐藏组的保留 id（`cmd_wire::sessions::groups::HIDDEN_GROUP`）：后端 `here_of` · `move_at` 与 face-core 合并照它认。
    //   TS · 手机都没有同名常量：桌面与手机都照 `groups-read` 里 `kind = hidden` 那一组的 id 交（桌面 `TabBarPrefs.hiddenGroup`），不写字面量。
    HIDDEN_GROUP: NONE,
    LOCAL: "J36",
    KEYS_NOT_NAMES: "J39",
    SEEN_KEEP_MS: "J53",
    // 失败信封的唯一一份（`failed.rs`）：`Failed` 的造法 · 取码兜底 · 拒绝那一形；后端 · 壳 · 文件窗口 · 手机核心都用它，界面读生成的 `Failed` 照摆，TS 侧没有孪生。
    failed: NONE,
    code_or_fallback: NONE,
    refused: NONE,
    // 推送 `changed` 那一臂的主题名与体上限（`Changed::topic` · `Changed::cap_body`）：后端发前判、壳按主题分订阅；界面不判主题、不判上限，TS 侧没有孪生。
    topic: NONE,
    // 本机后端转来的别台那一件说的是哪一台（`Relayed::machine`）：后端补欠的那一格、壳按台分收口时读；界面不碰这一帧，TS 侧没有孪生。
    machine: NONE,
    // 拨号的线上形状（`dial.rs`）：只剩数据（没开成 · 竞速次序住 ssh-dial）。界面不碰拨号的行，TS 侧没有孪生。
    OLD_BACKEND_MARKER: NONE,
    // FNV-1a 的唯一一份（只求稳定的摘要；号色兜底的家是后端 `color_fallback`，见 J35）：界面不算摘要，TS 侧没有孪生。
    FNV64_BASIS: NONE,
    fnv1a64_from: NONE,
    fnv1a64: NONE,
    fnv1a32: NONE,
    // 一组一条的一项结局只填键与结局、别的格缺席（后端拼结局 · 壳的判据造样本用）：TS 侧只读回包，没有孪生。
    bare: NONE,
    is_local: "J36",
    is_remote: "J36",
    // 块的三个构造函数（`record.rs`）：字节数跟着正文 / 内容算、大小那一格由后端照字节写好（`sizeText`），界面照抄，TS 侧没有孪生。
    text: NONE,
    prose: NONE,
    tool_result: NONE,
    // `history-search` 入参 `scope` 的那个词（`SearchScope::word`，后端口径那一层读）：界面按生成的 TS 类型发，TS 侧没有孪生。
    word: NONE,
    // 造一台 · 本机那一个 · 远端名 · 分过本机之后的两态：界面没有孪生（它直接拿串比，判法只在 `ipc/origin.ts`）。
    local: NONE,
    host_name: NONE,
    named: NONE,
    route: NONE,
    // 形状对不上那个码与那一句（`copy-core::backend_differs`）只在 monitor：它比指纹、它写好带机器名的那一句，界面照抄拒绝里的话。
    SHAPE_DIFFERS: NONE,
    // 会话未读数 ⇒ 写好的字（`SessionUnread::counted`）：后端 watcher 每条连接数完照它写，界面照摆。
    counted: "J52",
    // 通道失败的本侧码（命令不认 · 排队满 · 断开 · 超时 · 撤了）：只由 `backend_route::CallError::code` 取，界面照抄回包里的码，TS 侧没有孪生。
    UNKNOWN_COMMAND: NONE,
    TOO_MANY_PENDING: NONE,
    DISCONNECTED: NONE,
    TIMEOUT: NONE,
    CANCELLED: NONE,
    // 应答的体超限那个码：只由 `InboundClient::body_over` 交，界面照抄回包里的码。
    BODY_TOO_LARGE: NONE,
    // 形状指纹表与查表：只有拿着 hello 的 Rust 那一侧（monitor 的 `Offer`）比，界面不比。
    SHAPES: NONE,
    shape_of: NONE,
    // typed 命令里撤不动的那几条（同一份生成物）：只有 monitor 的 `Offer::withdraw` 读，界面不撤单。
    UNCANCELLABLE: NONE,
    // 文件管理那一族的线上类型：路径字节的那一形（`{"b16"}` 的键 · 取字节）。界面只发 `files-delete-session`，不解路径字节。
    HEX_KEY: NONE,
    // 那一形的十六进制编解码（后端 · 分块传 · 文件窗口同一份）：界面不解路径字节，TS 侧没有孪生。
    to_hex: "J50",
    from_hex: NONE,
    // 远端路径按字节切（上一级 · 尾段 · 拼一项 · 两条的公共上级）：文件窗口 · 开窗入口 · 一组的计划都调这一份；界面不切远端路径，TS 侧没有孪生。
    parent: NONE,
    tail: NONE,
    child: NONE,
    common_dir: NONE,
    // 几对整条路径 ⇒ 一条 `files-copy`（`FilesCopyReq::of_pairs`）：文件窗口 · 一组的计划照它拼；界面不拼文件命令，TS 侧没有孪生。
    of_pairs: NONE,
    // 窗口与本机后端之间一段多大（存大文本截段 · 拉图分段，`files::RELAY_PART`）：界面不截段，TS 侧没有孪生。
    RELAY_PART: NONE,
    // 摘要的十六进制长度（`Sha256Hex` 照它判；后端 digest · 文件窗口 editor 都引它）：界面不认摘要，TS 侧没有孪生。
    SHA256_HEX_LEN: NONE,
    // 一批会话一问的上限（`sessions-batch` · `session-batch` · `terminals-end` 与攒撤销那几问都照它）：后端判，界面不数，TS 侧没有孪生。
    MAX_BATCH: NONE,
    bytes: NONE,
    // base64 编 · 解（`b64.rs`）：界面不编不解，TS 侧没有孪生。
    b64_encode: "J47",
    b64_decode: "J47",
    // xterm 键码那一张表（`keys.rs`）：编码 · 解码两个口 ＋ 键的线上名 · 一下的记号（JNI 两侧与金样同一形）。界面不送键码，TS 侧没有孪生。
    presses_bytes: "J48",
    presses_of: "J48",
    // 一趟 capture 的退出码（`dial.rs::Captured::exit_code`）：界面不拿 capture，TS 侧没有孪生。
    exit_code: "J49",
    ALL: NONE,
    wire: NONE,
    from_wire: NONE,
    token: NONE,
    from_token: NONE,
    // 路径字节当集合键 · 推送 `key` 用的那一串（`files-ls` 每行的键、`changed {files_dir}` 的键）。界面不列目录，TS 侧没有孪生。
    key: NONE,
    // `calls!` 表里每条的名字 · 哪几条回包的哪一列带记录（形状，判认不认得的是 `face_core::record`）。
    //   界面按生成的 TS 类型收、不另判，TS 侧没有孪生。
    COMMANDS: NONE,
    records_cell: NONE,
    // 判据用的照类型解再写回（手机生成的类写回要与它逐字节同）；TS 侧没有孪生。
    typed_text: NONE,
    // 通用记录的两处纯形状（`record`）：「谁说的」那一格的线上词（`Speaker::kind`，骨架索引也存它）· 没有正文的那一形（`UserText::of`）。
    //   界面直接读记录上的 `kind`，不另判，TS 侧没有孪生。
    kind: NONE,
    of: NONE,
    // 认不出的那一条（`record`）的形状：原文摘录的截法 · 认得的那几类（那一句与判法住 `face_core::record`）。
    //   界面照记录上写好的 `text` · `excerpt` 画，TS 侧没有孪生。
    EXCERPT_BYTES: NONE,
    excerpt_of: NONE,
    BODY_TAGS: NONE,
    // 线上 `failed` 那一格的兜底码（`Failed::code_or_fallback` 引它）：界面照回包里的码判，TS 侧没有孪生。
    FALLBACK_CODE: NONE,
    // 部署够不着那台的那一码（`UNREACHABLE`，两边引同一份常量）：界面照回包里的码判，TS 侧没有孪生。
    UNREACHABLE: NONE,
    // 帧的线上形（`frame`）：一行解一帧 · 宿主那个词（`terminals-list` 的 `host` 与容器那一格同一套）。
    //   解帧的是 Rust 那几端（壳 · 通信层 · 手机核心）；界面读壳转过的载荷，TS 侧没有孪生。
    decode: NONE,
    // 一行的 `kind`（帧门与解帧共用）：界面不解线上帧，TS 侧没有孪生。
    kind_of: NONE,
    // 接常驻流那两行（`attach`）的一整行写法：握手只在 Rust 那几端（后端 · 通信层 · 本机宿主），界面不握手，TS 侧没有孪生。
    line: NONE,
    as_wire: NONE,
    // 帧表（`frame_shapes` · `frame::gated_tys`）与指纹算法（`fingerprint`，测试档；`shape_text` 算指纹前剥注释）：两端比的那一张由类型现算；界面不比，TS 侧没有孪生。
    FRAMES: NONE,
    gated_tys: NONE,
    ty_of: NONE,
    fnv32: NONE,
    shape_text: NONE,
    // 传输入参补上机器名（`on`，文件窗口拼寻址本机的 `transfer-copy` 用）。界面不开单，TS 侧没有孪生。
    on: NONE,
    // 线上一家 agent 的名字（`AgentKind`）：收下 · 取串。不是判定（kind ⇄ 路由名那一换住后端 `agents`）；界面拿生成的类型当串用，没有孪生。
    new: NONE,
    as_str: NONE,
    // cc-bus 信封里哪几种动作必须带 `re`（`BusAct::needs_re`）：后端信封校验那一处调它；界面只显示、不发信，TS 侧没有孪生。
    needs_re: NONE,
    // 带键集合手上那份照答换（`sync::Hand::apply`）：Rust 消费方与手机 `SyncHand` 照同一份金样；界面问本机后端拿整份、不换，TS 侧没有孪生。
    apply: NONE,
    // 一台的清单拆成「头 ＋ 行」· 拼回去（`listing::Listing`，`history-listing` 那一问的带键集合两头用）：只搬格子、没有判断；界面不收这一形，TS 侧没有孪生。
    split: NONE,
    join: NONE,
    // 手上那份照先后摊开（`sync::Hand::in_order`）：同上，界面不存手上那份。
    in_order: NONE,
    // 需手动答的那一格的两个写口与一个读口（`needs::Needs::answer_with` · `Needs::manual` · `Needs::ask`：答得了 · 答不了二选一住类型 `NeedsReply`）；
    //   答不答得了那一判住后端 `agents::asks::Asked::manual`。界面只照 `ask` 在不在挑画选项还是画 `manualText`，不写这两格，TS 侧没有孪生。
    answer_with: NONE,
    manual: NONE,
    ask: NONE,
    // 这颗点说在等人（`frame::SessionDot::waits_for_human`，哪几颗算住 `SessionDot::WAITING`）：界面照生成物 `WAITING_DOTS` 查（J51）。
    waits_for_human: "J51",
    // 状态点画成什么（`dot_look`：`SessionDot::look` · `MachineDot::look`）：两端照生成物 `dot-looks.ts` · `DotLooks.kt` 画，TS 侧没有孪生。
    look: NONE,
    WAITING: "J51",
    // 附件目录的名字与编号的认法（`sessions::record::attachment::layout`）：落附件的后端 · 手机核心照它；界面只摆回包里的路径，TS 侧没有孪生。
    DIR: NONE,
    GITIGNORE: NONE,
    GITIGNORE_BODY: NONE,
    ID_LEN: NONE,
    id_of: NONE,
    is_id: NONE,
    rel_of: NONE,
    parse_rel: NONE,
    // 投一句那台回的码怎么分 · 等多久（`sessions::record::queue`）：码怎么分由本机后端那张待发桌子调核心判，界面不分码，只拿生成物 `judgment-rules.ts` 里的 `PUT_WAIT_MS` 定说一句等多久；手机读 `gen/Generated.kt`，都不另写一份。
    PUT_NO_RECEIPT: NONE,
    PUT_READ_LIST: NONE,
    PUT_WAIT_MS: NONE,
    // 远端那台不认的机器名（`UNKNOWN_MACHINE`）· 一台的「这里」怎么认（`here_of`）：后端 · 手机核心照它判，界面照回包摆，TS 侧没有孪生。
    UNKNOWN_MACHINE: NONE,
    here_of: NONE,
    // 记录收到那一刻 · 需手动与轮次收到的格（`received_*`）· 历史分页那一窗（`window`）：后端写进回包、界面照抄，TS 侧没有孪生。
    received_at: NONE,
    received_needs: NONE,
    received_turns: NONE,
    window: NONE,
  },
  "face-core": {
    // 会话栏与组（`face-core/src/bar.rs` · `groups.rs`：rank 铸法 · 栏上先后 · 摆栏 · 落点算术 · 组名与嵌套）：本机后端与手机核心同一份，
    //   界面照栏成品画（`tab-bar-view.ts` 不排不铸），TS 侧没有孪生。
    DIGITS: NONE,
    MAX_DEPTH: NONE,
    NAME_MAX: NONE,
    RANK_MAX: NONE,
    between: NONE,
    lay: NONE,
    name_for: NONE,
    nest_chain: NONE,
    order: NONE,
    plan: NONE,
    rank_ok: NONE,
    records: NONE,
    // 待发的状态机（`face-core/src/outbox.rs`）：本机后端那张待发桌子与手机核心同一份；桌面界面只照桌子推来的成品画（`outbox.ts` 不判），TS 侧没有孪生。
    after_cut: NONE,
    due: NONE,
    edit_held: NONE,
    edit_unclear: NONE,
    end: NONE,
    expired: NONE,
    put_try: NONE,
    row: NONE,
    same_as: NONE,
    settle: NONE,
    went_in: NONE,
    withdraw_end: NONE,
    withdraw_plan: NONE,
    // 远端屏那一跳（`face-core/src/screens.rs`：命令词 · 没开成时 stderr 那一行的写与读）：那台的 `--screen-attach` 写、本机后端与手机核心读；
    //   界面只照摆后端 · 核心写好的那一句，TS 侧没有孪生。
    ATTACH: NONE,
    HOLD: NONE,
    FAILED_PREFIX: NONE,
    attach_argv: NONE,
    failed_line: NONE,
    refusal: NONE,
    // ↗ 浮层那一张（`face-core/src/front.rs`：窗口那一跳每种结局码的那一张 `missed_faces` · 会话为什么没有链 `Unplaced::face`）：只有本机后端写、壳照结局码挑、界面照摆；TS 侧没有孪生（A16-1-8）。
    missed_faces: NONE,
    face: NONE,
    // 历史那几行按哪台换说法的两格（`face-core/src/history_asks.rs`）：本机后端写行时算、界面照摆；TS 侧没有孪生。
    reveal_of: NONE,
    delete_ask: NONE,
    delete_ask_named: NONE,
    // 认不出的那一条（`face-core/src/record.rs`）：那一句 · 那一形（后端适配层与手机核心同一份；逐条判认不认得住手机核心 `record.rs`）；
    //   界面照记录上写好的 `text` · `excerpt` 画，TS 侧没有孪生。
    unread_text: NONE,
    unread_body: NONE,
    // 人说的话怎么切段 · 派活那段 · 命令输出先露几行 · 接在一串后面的重试画不画（同在 `face-core/src/record.rs`）：
    //   后端适配层写进记录、手机核心同一份；界面照记录上的 `parts` · `*_fold` · 画法摆，TS 侧没有孪生。
    said_parts: NONE,
    brief_parts: NONE,
    output_fold: NONE,
    retry_draw: NONE,
    // 几台的搜索结果合一份、写结果头那一句（`face-core/src/search.rs`；本机后端扇出完 · 手机核心逐台问完都调它）：界面只照抄合好的那一份。
    merge: "J15",
    // 最近优先那一条排法 · 几台并一列（`face-core/src/column.rs`；后端每台花片段预算 · 合搜索结果 · 历史页 · 手机会话屏同一份）：
    //   界面只照抄排好并好的那一份，TS 侧没有孪生。
    sort_by_recency: "J15",
    merge_by: "J15",
    // 分叉挂父（`face-core/src/column.rs`）：历史页那一列由本机后端摊好、手机照核心交的画，TS 侧没有孪生。
    nest: NONE,
    // 一台的会话簿（`face-core/src/book.rs`：帧折成整份 · 那台看不见时那一张脸）：壳与手机核心折、界面照画，TS 侧没有孪生。
    unseen: NONE,
    fold: NONE,
    seat: NONE,
    seats: NONE,
    unseen_now: NONE,
    forget: NONE,
    // 一台的活卡板（`face-core/src/live.rs`：活卡帧折成整份 · 卡头那一行）：本机后端与手机核心折、界面照画（`live-card.ts` 不认 `op`），TS 侧没有孪生。
    apply: NONE,
    cards_of: NONE,
    // 一台的会话簿（`face-core/src/book.rs`：折一帧回该推的那一格 · 拼一条 · 出整本）：本机后端与手机核心折，界面只收成品，TS 侧没有孪生。
    step: NONE,
    seat_now: NONE,
    whole: NONE,
    clear: NONE,
    len: NONE,
    is_empty: NONE,
    // 几台的需手动合成一份（`face-core/src/needs.rs`：照 rank 排 · 数总数；本机后端 `sessions-needs-merge` · 手机核心 `NeedsFace.merge` 同一份）：界面照抄合好的那一份，TS 侧没有孪生。
    merge_needs: NONE,
    rank_of: NONE,
    // 合好的一项落待答请求还是需手动（`face-core/src/needs.rs::column_of`：会话且那台交了 `ask` ⇒ 待答请求，其余需手动）：
    //   `merge_needs` 分两列时调它，本机后端与手机核心同一份；界面照两列画，TS 侧没有孪生。
    column_of: NONE,
    // 没答上那台的那一句（`face-core/src/needs.rs`：断着 · 到期 · 撤了 · 答错 · 读不懂）与一台回包拆成需手动 · 搜索各一份（`needs.rs` · `search.rs`）：本机后端与手机核心同一份，界面照抄，TS 侧没有孪生。
    missed: NONE,
    needs_reply: NONE,
    search_reply: NONE,
    // 摊一列的切段与「分叉 N」那一句（`column::sections` · `column::forks_text`）：本机后端与手机会话屏同一份；界面照回包的 `sections` · `forksText` 摆，TS 侧没有孪生。
    sections: NONE,
    forks_text: NONE,
  },
  "md-core": {
    // 解析 · 分段 · 高亮（`md-core/src/{parse,segment,highlight}.rs`）：后端算、两端照 `Doc` 排；TS 侧的孪生见 J40。
    parse: "J40",
    segment: "J40",
    seg_blocks: NONE,
    SEG_BYTES: NONE,
    // `Highlighter` 的几个口：建 · 一段的 hl · 真算过几次 · 缓存占多少字节。
    new: NONE,
    seg: "J40",
    tool_result: "J40",
    ref_text: "J40",
    with_refs: "J40",
    parse_marked: "J40",
    computed: NONE,
    bytes: NONE,
    // `Growing`（活卡里一段正在长的正文）：接一截 · 整段重来 · 读原文 · 读块；解析本身仍是 `parse` 那一家（J40），TS 侧不解析。
    push: NONE,
    reset: NONE,
    src: NONE,
    blocks: NONE,
  },
  "copy-core": {
    // 断着 ⇒ 写类为什么做不了（那台离线 · 与 cc-monitor 断开）：本机后端菜单成品（经 pick-core `refused_here`）· 文件窗口命令栏 · 编辑页［保存］· 关窗那一问都问它；界面不列文件，没有孪生。
    write_refused: NONE,
    backend_old: "J22",
    backend_differs: NONE,
    // 测试按文案键断言用（占位处任意值）；TS 那一侧的同形在测试支架 `tests/test-support/copy-pattern.ts`，不是生产判定。
    copy_matches: NONE,
    // 同上，只钉给了值的那几格（TS 那一侧是 `copyPattern(键, 已知值)`）。
    copy_matches_with: NONE,
    copy_text: "J11",
    format_duration: "J24",
    format_elapsed: "J24",
    short_duration: "J28",
    rel_duration: "J28",
    // 会走的钟填 `{dur}`：手机经 JNI 调它；桌面那一份是 J28 读口里的 `clockNow`。
    clock: "J28",
    size_text: "J31",
    count_text: "J32",
    // 路径的显示形（家那一截写成 `~`）：后端与壳把显示形写进回包，界面 · 手机照抄，TS 侧没有孪生（`kit/path.ts::homeShort` 已删）。
    home_short: NONE,
    home_short_bytes: NONE,
    // 短写的计数（`2.1M`）：只后端写进成品（额度「1% ≈ 多少」那一格），界面照抄，TS 侧没有孪生。
    count_short: NONE,
    // 截断 · 首个非空行 · 压空白（`text` 模块）：TS 侧只剩排队那一行的 `firstLineOf`（J42 open）。
    clip: "J42",
    clip_flat: "J42",
    collapse_ws: "J42",
    first_line: "J42",
    local_machine: "J22",
    peer_machine: "J22",
    machine_word: "J22",
    offline: "J22",
    reply_unreadable: "J22",
    unavailable: "J38",
    TABLE_JSON: NONE,
    // 叶子把内嵌的那一张交进来 · 装上的那一份 · 取文用的那一张 · 没装时读盘那一张：TS 侧读口是 `copy-table.ts`（Vite 读同一个目录），没有孪生。
    install: NONE,
    installed: NONE,
    table: NONE,
    table_on_disk: NONE,
    // 带上限整读超了那一句（上限 · 实际大小）：读盘的几处都经它，界面不整读、没有孪生。
    over_cap_text: NONE,
    // 天数 ⇒ 公历（后端 · monitor · 文件窗口写日期与「复制详情」的时刻都经它）；界面那一份 TS 删了（J23 zero）。
    civil_from_days: "J23",
    // 「复制详情」那几行的排法（`detail` 模块：项名闭集 · 一项一行 · 原话截断 · 时刻写法）：三端写详情只经这一份，
    //   界面只把它接在屏上那句下面原样复制（`kit/detail.ts`），TS 侧没有孪生。
    ALL: NONE,
    RAW_CAP: NONE,
    block: NONE,
    // 通道断了那一份（壳与文件窗口两个 Rust 端共用；界面不写通道详情，壳写好交它）。
    channel: NONE,
    // 一次失败的复制详情（时刻 · 机器或本机 · 命令 · 码 · 原话）：后端排它自己的错、壳排壳自己的错都经这一份；界面只收写好的详情，TS 侧没有孪生。
    failure: NONE,
    has: NONE,
    has_block: NONE,
    insert: NONE,
    item: NONE,
    // 别台写好的那份补上这边的原话（已有原话照它）：后端拼复制详情时用，界面只收写好的详情。
    or_raw: NONE,
    // 「对象」那一项（只收标识：会话写机器 ＋ 短 sid，不写标题）；界面不写详情。
    target: NONE,
    // 「码 ＋ 一句 ＋ 原话 ＋ data」（`said` 模块，后端与共享契约 crate 同一份）：界面只收后端写好的句子与详情，TS 侧没有孪生。
    and_raw: NONE,
    coded: NONE,
    copy_detail: NONE,
    logged: NONE,
    recoded: NONE,
    retold: NONE,
    with_data: NONE,
    with_raw: NONE,
    with_written: NONE,
    wrap: NONE,
    // 契约错交整份 Said（那一句 ＋ 英文诊断进原话）：后端 · 拨号核心写；界面只收那一句与复制详情，TS 侧没有孪生。
    malformed_said: NONE,
    many: "J27",
    one: "J27",
    // 读回别处写好的一份详情（后端读装后端那一步的详情）；界面不取。
    parse: NONE,
    maybe: NONE,
    new: NONE,
    os_word: NONE,
    render: NONE,
    stamp: NONE,
    truncate_raw: NONE,
    // 下层 IO 错 → 原因词（`reason` 模块）：后端 · 壳写句子时取词，TS 侧不碰 IO 错，没有孪生。
    io_reason: NONE,
    // 写命令的码 → 原因词（同一模块）：一组里没做成的那一项只带码与原话，后端拼结局时取词；TS 侧照回包里那个词画，没有孪生。
    code_reason: NONE,
    // SFTP 状态码 → 原因词（同一模块）：只有后端的 SFTP 那一层用，TS 侧没有孪生。
    sftp_status_reason: NONE,
    // 子进程起不来 → 原因词（同一模块）：只有后端起子进程那一口用，TS 侧不起进程，没有孪生。
    spawn_reason: NONE,
    // 每台机器「态 ⇒ 字 / 样子」那几张表（`machine` 模块，W32 从后端 deploy::machine 挪来；本机后端与手机核心同跑）：词与问题行那一句是 J37；点 · 条 · 修法 · 本机那一格只交成品，界面照画，没有孪生。
    word: "J37",
    said: "J37",
    dot: NONE,
    strip: NONE,
    label: NONE,
    local: NONE,
  },
  "copy-table": {
    // 文案表的编译期内嵌（叶子依赖它，入口头一件事交给 copy-core）：TS 侧经 Vite 读同一个目录，没有孪生。
    TABLE_JSON: NONE,
    install: NONE,
  },
  "creds-core": {
    ACCOUNTS_FIELD: NONE,
    ALL: NONE,
    AUTH_STYLE_FIELD: NONE,
    BASE_URL_FIELD: NONE,
    create_private: NONE,
    DEFAULT: NONE,
    expose_for_auth_header: NONE,
    // 登录令牌（订阅号续期）：读 / 写回 / 请求体三个纯函数；TS 侧零处碰凭据。
    merge_secret: NONE,
    merge_tokens: NONE,
    refresh_body: NONE,
    secret_in: NONE,
    same_secret: NONE,
    // 中转口的钥匙：给门造比对口（定长时间）· 宿主取明文；TS 侧零处碰钥匙。
    matches: NONE,
    expose_for_relay_key: NONE,
    // 起会话时把号目录里的长期令牌设进那一家进程的环境（宿主取明文）；TS 侧零处碰令牌。
    expose_for_session_env: NONE,
    field_value: NONE,
    from_field_value: NONE,
    is_configured: NONE,
    is_empty: NONE,
    judge: NONE,
    KEY_FIELD: NONE,
    LEGACY_ACCOUNT_ID: NONE,
    len: NONE,
    masked: NONE,
    MASK_KEEP: NONE,
    merge_account_base_url: NONE,
    merge_account_key: NONE,
    // 号的鉴权式 · 模型名映射那两格与删 key 的纯变换（后端写口 · 清单行调它；TS 侧只经生成物拿成品，没有孪生）。
    MODELS_FIELD: NONE,
    drop_account_key: NONE,
    merge_account_auth_style: NONE,
    merge_account_models: NONE,
    slots: NONE,
    merge_key: NONE,
    needs_attention: NONE,
    new: NONE,
    ordered_keys: NONE,
    parse: NONE,
    // 自家秘密文件的权限：开一次、按句柄量（后端读凭据文件与中转钥匙都经它）· 量不动时的结论 · 上屏那一句；TS 侧零处判权限。
    open_checked: NONE,
    open_failed: NONE,
    verdict_at: NONE,
    // Windows 判宽的白名单与「这条掩码碰不碰得到内容」（纯）；TS 侧没有孪生。
    TRUSTED_SIDS: NONE,
    mask_reaches: NONE,
    read_accounts: NONE,
    // 删号 · 回滚那两步的纯变换（后端账号库那一族调它；TS 侧没有孪生）。
    remove_account: NONE,
    restore_account: NONE,
    read_auth_style: NONE,
    read_key: NONE,
    // 常量 `TEMPLATE` → 运行期拼的 `template()`（三句说明住文案表）；报错的话 `StoreError::said`（带路径）。
    said: NONE,
    template: NONE,
    to_pretty_json: NONE,
    // 凭据文件收成只本人可读写（`perm::restrict_private`）：写凭据的后端与壳照它；界面不碰文件权限，TS 侧没有孪生。
    restrict_private: NONE,
  },
  // `gate-core` 那一格删了：它收成后端模块（`control/sessions/terminals/gate_rules.rs`），不再是共享 crate，不在本表人群里。
  // monitor ↔ 文件窗口进程的契约：开窗种子 · 就绪行 · 开终端那一问（TS 侧无孪生）。
  "filewin-contract": {
    // 通道上带体的那一问：JSON 后跟 `\n` 再跟体（`join_body` · `split_body`），TS 没有对应的一份。
    join_body: NONE,
    split_body: NONE,
    BIN_ENV: NONE,
    // 「这扇窗手上有什么会被打断」那一条的名字（窗口说给 monitor、monitor 自己接）；TS 侧没有孪生。
    FILEWIN_BUSY_OP: NONE,
    // 就绪那一行打头的记号与认它的那一判（窗口进程在 stderr 上说那一行）；TS 侧零孪生。
    READY_MARK: NONE,
    is_ready_line: NONE,
    // 窗口进程挑不出显卡时那一句里的记号（窗口进程说、monitor 认），TS 侧零孪生。
    NO_GRAPHICS_ADAPTER: NONE,
    TERMINAL_OPEN_OP: NONE,
    decode_ready: NONE,
    decode_request: NONE,
    encode_ready: NONE,
    encode_request: NONE,
    terminal_open_args: NONE,
    terminal_open_cwd: NONE,
    // 「开另一台的文件窗口」那一问（窗口 → monitor），TS 侧零孪生。
    FILEWIN_OPEN_OP: NONE,
    // 文件窗口订一组的进度（`files-batch/<票>`，monitor 按票转），TS 侧零孪生。
    FILES_BATCH_KIND_PREFIX: NONE,
    filewin_open_args: NONE,
    filewin_open_theme: NONE,
    // 「在计划里看」那一问（窗口 → monitor → 主窗口），参数形状只在这里；TS 侧收的是壳发的事件（`window-events.ts`），零孪生。
    PLAN_OPEN_OP: NONE,
    plan_open_args: NONE,
    plan_open_target: NONE,
    // 窗口的样子：令牌解成数只在这里（主界面那一侧只按名单读计算值、原样交过来，不解析；
    //   名单只住契约 `THEME_TOKENS`，界面读生成物 `generated/filewin-theme-tokens.ts`（`theme_tokens_export.rs` 写））。
    THEME_TOKENS: NONE,
    from_tokens: NONE,
    parse_css_color: NONE,
    parse_font_families: NONE,
    parse_px: NONE,
    parse_shadow: NONE,
  },
  // 前端宿主原语（两个前端共用、后端不链）：自有状态文件的原子写 · 窗口夹进工作区；TS 侧零孪生。
  "host-core": {
    atomic_write_json: NONE,
    // 前端两个包整读一份文件只经这两样（原文 · 字节），上限是调用方声明的那道 `Cap`；TS 侧没有孪生。
    read_capped: NONE,
    read_capped_bytes: NONE,
    fit_into_work_area: NONE,
    // 主窗 / 设置窗摆进工作区正中（宿主那一侧用；TS 侧没有孪生）。
    center_in_work_area: NONE,
    // 屏上一点所在那块屏的工作区（文件窗口改缩放之后再夹；只 Windows 问得到）；TS 侧没有孪生。
    work_area_at: NONE,
    // 这一份编给的系统与架构（monitor 写「复制详情」里「本机」那一行）；TS 侧零孪生。
    OS: NONE,
    ARCH: NONE,
  },
  // 两个前端包的 Windows 进程清单：构建脚本里编成资源 · 测试程序读回；TS 侧没有孪生（界面不碰进程清单）。
  "win-manifest": {
    embed_for_every_artifact: NONE,
    embed_icon_for_bins: NONE,
    assert_own_process_carries_it: NONE,
  },
  // 交给 Win32 的路径（长路径前缀）：后端 · monitor · 文件窗口 · creds-core 共用那一份；TS 侧不碰 Win32。
  "win-path-core": {
    win32_long_path: NONE,
    win32_path: NONE,
    // 给人看的路径摘掉长路径前缀（后端写进句子之前）；TS 侧只照后端写好的句子显示，没有孪生。
    shown: NONE,
  },
  // 本人通道（Unix 套接字 ＋ 对端 uid）：后端 · monitor 同一份平台原语，不判业务；TS 侧没有孪生。
  "own-chan": {
    try_hold: NONE,
    bind: NONE,
    connect_blocking: NONE,
    set_read_timeout: NONE,
    set_write_timeout: NONE,
    into_async: NONE,
    peer: NONE,
    accept: NONE,
    connect: NONE,
    // 落点是不是一个文件（Unix 套接字 ⇒ 是；Windows 命名管道 ⇒ 不是）· 管道忙时等多久 · 对端 / 服务端进程号 · 阻塞读写：同一份平台原语。
    BOUND_AS_FILE: NONE,
    BUSY_WAIT_MS: NONE,
    peer_pid: NONE,
    server_pid: NONE,
    read: NONE,
    write: NONE,
  },
  // 进程怎么收场（触发的写法与判法 · 收场入口 · 只一个 · 只在根下清 · 按 pid 停 · /proc stat 怎么切）：开发调度的编译节点 · 后端 · platform-core 同一份；
  // 界面不判收场，TS 侧没有孪生（`/proc/<pid>/stat` 怎么切是 J43 那一条的家）。
  "life-core": {
    fired: NONE,
    // 触发是不是一段持续的时长（`Trigger::is_span`）：界面不判收场，TS 侧没有孪生。
    is_span: NONE,
    asked: NONE,
    wind_down: NONE,
    psi_some: NONE,
    psi: NONE,
    parse_meminfo_available: NONE,
    mem_available: NONE,
    mem_total_mib: NONE,
    cgroup_dir: NONE,
    totals: NONE,
    free_bytes: NONE,
    rlimit_nproc: NONE,
    zombie: NONE,
    parse_stat: "J43",
    stat: NONE,
    account_threads: NONE,
    exclusive: NONE,
    shared: NONE,
    POLL_MS: NONE,
    open: NONE,
    same: NONE,
    signal: NONE,
    gone_within: NONE,
    ALL: NONE,
    name: NONE,
    from_name: NONE,
    text: NONE,
    threshold: NONE,
    holds: NONE,
    parse: NONE,
    merge: NONE,
    render: NONE,
    get: NONE,
    AFTER_HITS: NONE,
    new: NONE,
    triggers: NONE,
    observe: NONE,
    refuses: NONE,
    soonest: NONE,
    ASIDE: NONE,
    set_aside: NONE,
    remove_entries: NONE,
    adopt: NONE,
    fresh_id: NONE,
  },
  // 等一个进程退出的平台原语（Linux pidfd · Windows 句柄 · 别处轮询）：后端 · monitor 同一份，不判业务；TS 侧没有孪生。
  "pidwatch-core": {
    pidfd_open: NONE,
    watch_pid_until_exit: NONE,
    PROCESS_QUERY_LIMITED_INFORMATION: NONE,
    SYNCHRONIZE: NONE,
    open: NONE,
  },
  // 相对路径拆成普通段的词法判定（本机写面 · 远端写围栏 · 解压条目同一道）：后端 · 拨号核心同一份；TS 侧没有孪生。
  "plain-path-core": {
    plain_segments: NONE,
    last_segment: NONE,
  },
  // 平台原语（目录锁 · 只给本人的目录 · 自家状态的原子写 · /proc stat · 进程表 · CREATE_NO_WINDOW）：后端 · 壳 · host-core 同一份；TS 侧没有孪生。
  "platform-core": {
    // 写一份不 fsync 的原子替换（`write_atomic_unsynced`：可丢的缓存那几份用）：只有后端写盘，TS 侧没有孪生。
    write_atomic_unsynced: NONE,
    create_new_private: NONE,
    write_atomic: "J43",
    PRIVATE_DIR_MODE: NONE,
    private_dir: "J43",
    private_dir_all: "J43",
    hold: "J43",
    try_hold: "J43",
    CREATE_NO_WINDOW: NONE,
    processes: "J43",
    // 本机时区：那一刻的偏移 · 时区名（去哪儿找归本包，算不算数由调用方给）· 名字长相 · 信封里给它留的位子；后端 · 壳 · 文件窗口都调它，TS 侧零孪生（界面不碰时区）。
    offset_secs: NONE,
    iana_name: NONE,
    looks_iana: NONE,
    TZ_ROOM: NONE,
    // 目录项落盘（`atomic::settle_dir`）与放锁失败的回报口（`dir::on_release_failed`）：写盘的那几个进程调它；界面不碰盘，TS 侧没有孪生。
    settle_dir: NONE,
    on_release_failed: NONE,
  },
  // 测试档的家一开始就是沙箱（各 crate 只在 dev 侧引它）；TS 侧没有孪生。
  "test-home": {
    SANDBOX_MARK: NONE,
    linked: NONE,
    sandbox_root: NONE,
    account_home: NONE,
    must_move: NONE,
    leaked: NONE,
    // 测试档那几格环境变量要不要摘（只判测试进程自己的环境）；TS 侧没有孪生。
    strays: NONE,
    // 判据要临时目录只从这一口拿（沙箱根底下、每拿一次一个新的空目录）；TS 侧没有孪生。
    scratch: NONE,
    // 判据看自己铺的临时目录里有什么只从这一口列（排好序的名字）；TS 侧没有孪生。
    list: NONE,
    // 判据写可执行文件只从这一口（旁稿经 cp 子进程落到目标，本进程不留写 fd）；判据要撑开 fork 到 exec 的窗口只从这一口起；TS 侧没有孪生。
    write_exe: NONE,
    forking: NONE,
    // 判据给目录改权限位只从这一口（不收文件：给文件设可执行位只经 `write_exe`）；TS 侧没有孪生。
    set_dir_mode: NONE,
    // 判据要「别人持着一把排他文件锁」只从这一口拿、经 `let_go` 放（unix 上是真子进程持锁，没拿上不说 ok）；TS 侧没有孪生。
    held_elsewhere: NONE,
    let_go: NONE,
    // 判据把本测试二进制清环境重起一次只从这一口拿（沙箱标记交给子进程，不另建沙箱根）；TS 侧没有孪生。
    rerun: NONE,
  },
  "cap-core": {
    // 带上限的同步读只经这三样（读到流尽 · 读一个窗口 · 读本机文件前的预检）：后端 · 壳 · 手机核心同一份；TS 侧没有孪生。
    read_capped_from: NONE,
    read_window: NONE,
    read_capped_regular: NONE,
    // 上限的字节数折成 `usize`（给拿 `len()` 比的调用处）：只在 `Cap` 上算这一处；TS 侧没有孪生。
    as_len: NONE,
    // 进后端的一行的上限（后端读行 · 文件窗口存盘装不装得进一行同取它）：界面不发大行 ⇒ TS 侧没有孪生。
    INBOUND_LINE_BYTES: NONE,
  },
  "relay-route-core": {
    // 本机后端自家那几份文件的留存与写盘节奏（各 `*_KEPT_MS` · `DAY_MS` · `CACHE_DEBOUNCE_MS` · `SEEN_FLUSH_MS` · `debounced` · `retained`）、
    //   退役名单（`RETIRED_HOME_ENTRIES`）· 声明表与骨架（`own_files` · `shaped`）· 待发落盘那一份（`OUTBOX_FILE` · `OUTBOX_REL`）：只有后端读写，界面照数据页回包画，TS 侧没有孪生。
    CACHE_DEBOUNCE_MS: NONE,
    DAY_MS: NONE,
    KEPT_OLDER_MS: NONE,
    LINEAGE_KEPT_MS: NONE,
    RETIRED_HOME_ENTRIES: NONE,
    ROTATION_KEPT_MS: NONE,
    SEEN_FLUSH_MS: NONE,
    SESSION_FILES_KEPT_MS: NONE,
    debounced: NONE,
    own_files: NONE,
    retained: NONE,
    shaped: NONE,
    OUTBOX_FILE: NONE,
    OUTBOX_REL: NONE,
    // 那台后端一条子命令在远端 shell 里那一行（`backend_line`：手机核心开看屏那一跳用）：界面不拼远端命令 ⇒ NONE。
    backend_line: NONE,
    // 数据目录里 monitor 那几样的名字（数据页本机那一问由本机后端列；壳 · 后端都从这里读）：TS 侧只照回包画 ⇒ NONE。
    MONITOR_DATA_ENTRIES: NONE,
    // 跨台写命令的结局簿（目录 · 文件声明）：只后端照编号记 · 读，界面不碰 ⇒ NONE。
    OUTCOMES_DIR_REL: NONE,
    OUTCOME_FILE: NONE,
    AUTO_LAUNCH_FILE: NONE,
    FILEWIN_VIEW_FILE: NONE,
    LOG_DIR_REL: NONE,
    BACKEND_STDERR_REL: NONE,
    BACKEND_STDERR_LOG_REL: NONE,
    // 握手目录两个名字（bash / zsh 接入块写终端记录、monitor `bind.rs` 读的契约；接入块模板由 Rust 填）：TS 侧零处写握手文件 ⇒ NONE。
    AWAIT_SUBDIR: NONE,
    REGISTRY_SUBDIR: NONE,
    // 家目录 · 数据目录的规则（两侧 Rust 同一份；默认住址、远端常驻后端按同一份推）；TS 侧零处读家目录 ⇒ NONE。
    home_dir: NONE,
    home_dir_from: NONE,
    // 常驻后端那三个子命令词（接 · 确保在 · 停）只住这里；后端 oneshot 表 · 壳 · 客户端都引它，TS 不读 ⇒ NONE。
    RESIDENT_ATTACH: NONE,
    RESIDENT_ENSURE: NONE,
    RESIDENT_STOP: NONE,
    home_dir_on: NONE,
    monitor_data_dir: NONE,
    DATA_DIR_ENV: NONE,
    HISTORY_ANNOTATIONS_REL: NONE,
    APIKEY_CREDENTIALS_REL: NONE,
    // 能当一个号的 id（过段闸 ＋ 不是「没说是哪个号」那一段 `_`）：轮换 · quota-probe · quota-warm 同问这一处；界面不判号 id，没有孪生。
    account_ok: NONE,
    UNDECLARED_ACCOUNT_SEGMENT: NONE,
    // 落盘文件的声明表：每份一行（落点 · 状态还是缓存 · 格式与版本 · 读上限），后端读写口按它读写；TS 侧没有孪生。
    ACCOUNT_CREDS_FILE: NONE,
    ACCOUNTS_MANIFEST_FILE: NONE,
    ACCOUNTS_MCP_FILE: NONE,
    ANSWER_PLUGIN_FILE: NONE,
    APIKEY_CREDENTIALS_FILE: NONE,
    ASSET_CATALOG_FILE: NONE,
    BACKEND_POLICY_FILE: NONE,
    BOOKMARKS_FILE: NONE,
    CC_BUS_INBOX_FILE: NONE,
    CC_BUS_STATE_FILE: NONE,
    CHORES_FILE: NONE,
    // monitor 的设置那一行（monitor `config.rs` 读写都取它的落点与读上限）；TS 侧没有孪生。
    CONFIG_FILE: NONE,
    GROUPS_OWED_FILE: NONE,
    HISTORY_ANNOTATIONS_FILE: NONE,
    HOST_FACTS_FILE: NONE,
    HOSTED_PROGRAM_FILE: NONE,
    SCREEN_FACTS_FILE: NONE,
    TRANSLATE_ALTS_FILE: NONE,
    TRANSLATE_ON_FILE: NONE,
    TRANSLATE_LANG_FILE: NONE,
    SCREEN_XAUTH_FILE: NONE,
    SCREEN_HOLD_MARK_FILE: NONE,
    SCREEN_SHOT_FILE: NONE,
    SCREEN_HANDS_FILE: NONE,
    SCREEN_HANDS_IMAGE_FILE: NONE,
    SCREEN_LOOK_FILE: NONE,
    SCREEN_SOP_FILE: NONE,
    SCREEN_OPERATOR_FILE: NONE,
    SCREEN_TASK_FILE: NONE,
    SCREEN_TASK_REPORT_FILE: NONE,
    FEATURES_FILE: NONE,
    KEY_FILE: NONE,
    KNOWN_HOSTS_FILE: NONE,
    LAST_SEEN_FILE: NONE,
    LAUNCH_ACCOUNTS_FILE: NONE,
    LAUNCH_NOTE_FILE: NONE,
    LINEAGE_FILE: NONE,
    LINEAGE_JOURNAL_FILE: NONE,
    LOGIN_REFUSED_FILE: NONE,
    LISTING_CACHE_FILE: NONE,
    MACHINES_FILE: NONE,
    PLAN_REVIEW_FILE: NONE,
    PREFS_FILE: NONE,
    QUOTA_FILE: NONE,
    REMOTE_LISTING_FILE: NONE,
    ROTATION_FILE: NONE,
    ROTATION_JOURNAL_FILE: NONE,
    SESSION_QUEUE_FILE: NONE,
    SESSION_UPSTREAM_FILE: NONE,
    SET_GROUPS_FILE: NONE,
    SKELETON_FILE: NONE,
    SKILL_LEDGER_FILE: NONE,
    SSH_CONFIG_FILE: NONE,
    STRATEGY_SOURCE_FILE: NONE,
    // 声明表一行的「下限抬于哪一版」（到期就红那条判据读它）；TS 侧没有孪生。
    floor_raised_in: NONE,
    foreign: NONE,
    json: NONE,
    kept: NONE,
    upgradable: NONE,
    // 声明表一行由主人类推出「状态还是缓存」· 那一行住哪一端；TS 侧没有孪生。
    kind: NONE,
    written_by: NONE,
    // 后端住在 `~/.cc-monitor` 里的那几样的相对路径（后端各写者引它、monitor 数据位置页按它列）；TS 侧没有孪生。
    ALL: NONE,
    ASSET_CATALOG_REL: NONE,
    EXT_BACKUPS_DIR_REL: NONE,
    ACCOUNTS_MCP_REL: NONE,
    // 账号库目录与它的清单名（后端账号管理 · 账号查询 · ccm 都经它；数据位置页按它列）。
    ACCOUNTS_DIR_REL: NONE,
    ACCOUNTS_MANIFEST_NAME: NONE,
    BACKEND_POLICY_REL: NONE,
    PREFS_REL: NONE,
    FEATURES_REL: NONE,
    MACHINES_REL: NONE,
    file_name_of: NONE,
    // 家目录底下一条相对路径的远端 POSIX 写法（部署叫暂存那一份用）；TS 侧没有孪生。
    home_shell: NONE,
    // 常驻后端的门牌（`<家>/run/` 目录 · 套接字 · 进程记录；宿主与后端同一个函数）；TS 侧没有孪生。
    LISTEN_DIR_REL: NONE,
    LISTEN_SOCKET_NAME: NONE,
    listen_dir_for: NONE,
    listen_socket_for: NONE,
    // 「这是一次沙箱跑」的标记（测试 / 台架起后端时带上）；TS 侧没有孪生。
    SANDBOX_ENV: NONE,
    POSIX_ALIASES_REL: NONE,
    PROFILES_REL: NONE,
    PROFILES_WRITTEN_REL: NONE,
    // 这台的插件名单（后端读写；界面经 plugins-list 拿成品）。
    PLUGINS_REL: NONE,
    PLUGINS_FILE: NONE,
    PS_ALIASES_REL: NONE,
    SKILL_LEDGER_REL: NONE,
    CHORES_REL: NONE,
    // monitor 的设置（monitor 写；后端换形只读；数据位置页按它列）。
    CONFIG_REL: NONE,
    // 计划要你看的认可与退回记录（后端 `plan/review.rs` 写；数据位置页按它列）。
    PLAN_REVIEW_REL: NONE,
    // 离线那台的上次值（后端写；数据位置页按它列）· 后端自己家里那一份清单（后端「文件与数据」逐样 stat 它）。
    LAST_SEEN_REL: NONE,
    // 这台的书签（后端 `control/files/bookmarks.rs` 写；文件窗口与手机按机器名问，界面不读）。
    BOOKMARKS_REL: NONE,
    OWN_HOME_ENTRIES: NONE,
    // 额度账 · 账号轮换（后端账号域写；数据位置页按它列）。
    QUOTA_LEDGER_REL: NONE,
    ROTATION_REL: NONE,
    ROTATION_JOURNAL_REL: NONE,
    // 会话血缘（后端 `lineage.rs` 写；数据位置页按它列）。
    LINEAGE_REL: NONE,
    // 会话血缘的追加日志（底本之后的改动，一次一行）。
    LINEAGE_JOURNAL_REL: NONE,
    // 起会话地址尾上的来处段（会话血缘：ccm 拼 · 中转切 · 门牌那几个函数认）；TS 侧没有孪生。
    ORIGIN_MARK: NONE,
    parse_origin: NONE,
    with_origin: NONE,
    // 起会话用的号 · 起会话便条（后端写；数据位置页按它列）。
    LAUNCH_ACCOUNTS_REL: NONE,
    LAUNCH_NOTES_DIR_REL: NONE,
    // 会话输入队 · cc-bus 收件箱（后端写；数据位置页按它列）。
    SESSION_QUEUE_DIR_REL: NONE,
    CC_BUS_DIR_REL: NONE,
    // 答题插件目录（ccm 换了启动器起会话时写；数据位置页按它列）。
    ANSWER_PLUGIN_DIR_REL: NONE,
    // 主机钥匙（拨号核心那份库，后端写；开终端那一行经 ssh 配置认它；数据位置页按它列）。
    KNOWN_HOSTS_REL: NONE,
    // 开终端那一行的 ssh 配置（后端写；数据位置页按它列）。
    SSH_CONFIG_REL: NONE,
    // 记录骨架目录（后端冷开扫描图落的缓存；数据位置页按它列）。
    SKELETON_DIR_REL: NONE,
    // 历史清单缓存（后端清单那一族落的缓存；数据位置页按它列）。
    LISTING_CACHE_REL: NONE,
    // 远端那几台的会话清单副本目录（后端 `history/remote_listing.rs` 落的缓存；数据位置页按它列）。
    REMOTE_LISTING_DIR_REL: NONE,
    // 家里另四样的落点（后端写；「文件与数据」按它列）。
    SET_GROUPS_REL: NONE,
    GROUPS_OWED_REL: NONE,
    STRATEGIES_DIR_REL: NONE,
    HOSTS_DIR_REL: NONE,
    SCREENS_DIR_REL: NONE,
    TRANSLATE_DIR_REL: NONE,
    // 后端落点（`~/.cc-monitor/bin/ccm`，两半同一份）；TS 侧没有孪生（界面那句话里的路径在文案表里）。
    BACKEND_LANDING_REL: NONE,
    BACKEND_LANDING_SHELL: NONE,
    // 留存区那一层的名字（落点那层 `bin` 底下；后端换版本前留住原来那一份、卸载一起删）；TS 侧没有孪生。
    BACKEND_KEPT_DIR_NAME: NONE,
    base_url: NONE,
    base_url_shape_ok: NONE,
    KEY_FILE_REL: "J14",
    key_shape_ok: NONE,
    // 把钥匙插进中转地址（`split_keyed_base_url` 的逆，给用户自己贴的那一段用）；TS 侧没有孪生。
    keyed_base_url: NONE,
    parse_target: NONE,
    PORT: NONE,
    prefix: NONE,
    route_path: NONE,
    segment_is_safe: NONE,
    split_keyed_base_url: NONE,
    STAGING_DIR_REL: NONE,
  },
  "shell-quote-core": {
    // 〔合并 TL3 续做〕`INVARIANTS §47` ② 自由文本那一层（拒绝集只收 NUL / CR / LF）进了本 crate：TS 侧零处拼 shell、零处判它 ⇒ NONE。
    FREE_TEXT_REFUSED: NONE,
    free_text_ok: NONE,
    // 交给 agent 的参数 / 登记备注那一格（可以跨行，只拒 NUL / CR）：TS 侧零处拼 shell、零处判它 ⇒ NONE。
    ARG_TEXT_REFUSED: NONE,
    arg_text_ok: NONE,
    posix_free_path_ok: NONE,
    windows_free_path_ok: NONE,
    posix_quote: "J4",
    // shell 赋值词（`NAME=值`）：TS 侧零处认它 ⇒ NONE。
    is_assignment: NONE,
    // 唯一 quote 的字节形（`$'…'`，非 UTF-8 目录开终端）与它的判定：TS 侧零处拼 shell、零处判它 ⇒ NONE。
    posix_quote_bytes: NONE,
    posix_free_path_bytes_ok: NONE,
    // `INVARIANTS §47` ① 标识符那一层。常量是规则的一部分（上界 · 放行的标点），TS 侧不抄它们：
    //   模型名那两格由 monitor 现生成进 `src/frontend/ui/generated/judgment-rules.ts`（生成物不是孪生）⇒ NONE。
    SESSION_ID_MAX: NONE,
    session_id_ok: "J5",
    MODEL_NAME_MAX: NONE,
    MODEL_NAME_EXTRA: NONE,
    model_name_ok: "J17",
    ACCOUNT_NAME_MAX: NONE,
    account_name_ok: "J18",
    // cc-bus agent id（共享 crate 一份）。
    bus_id_ok: "J12",
    // 启动器命令片段白名单（§47 ③）；两个常量是规则的一部分，TS 不抄 ⇒ NONE。
    launcher_refused_char: "J3",
    LAUNCHER_EXTRA: NONE,
    LAUNCHER_HOME_PREFIX: NONE,
  },
  // 上游 base URL 能不能用（中转解析 · 上游选择装表 · 写口 · 出网口共用；界面不判）。
  "upstream-url-core": {
    SCHEMES: NONE,
    LOOPBACK_NAME: NONE,
    code: NONE,
    parse: "J9",
    upstream_is_loopback: "J9",
    usable: "J9",
  },
  // 部署那一族的契约（`deploy-core` 拆开：判定那一半进了后端 `deploy` crate，这里只剩两侧对上的形状）。TS 侧零处判部署 ⇒ 全 NONE。
  "deploy-contract": {
    // 槽目录名与槽名的拼 / 解（壳落槽 · 后端读槽同一份）；TS 侧不碰槽。
    SLOTS_DIR: NONE,
    slot_name: NONE,
    of_slot_name: NONE,
    LINES: NONE,
    STAMP_OPEN: NONE, // 身份戳界标（后端拼戳 · monitor 扫字节两侧同一份；TS 不扫字节）
    STAMP_CLOSE: NONE,
    build_order: NONE,
    build_relation: NONE,
    identity_of_bytes: NONE,
    key_of: NONE,
    of_ids: NONE,
    label: NONE,
    raw: NONE, // 拒绝里那台答的原话（进复制详情；TS 不判拒绝）
    say: NONE,
    this_machine: NONE,
    // 整份读一份后端字节的上限（`BACKEND_BYTES_MAX`）：本机后端换落点 · 部署 · 手机核心装后端照它；界面不读后端字节，TS 侧没有孪生。
    BACKEND_BYTES_MAX: NONE,
  },
};

/** 整 crate 排出人群的那一个，与现核它的依据。 */
const TEST_INFRA_CRATE = "guard-core";

/**
 * 提到 `guard-core` 的那几份 `Cargo.toml` 之外还有哪些（现核「只作 dev 依赖」的人群）：
 * 两份顶层工作区 ＋ 每个 `crates/*` 自己那份（按盘上 crate 目录现生成，见下）。
 */
// 文件窗口独立成包，它的清单也是顶层清单（它的 guard-core 只在 dev 侧）。
const CARGO_TOMLS_TOP = [
  "src/frontend/shell/Cargo.toml",
  "src/frontend/filewin/Cargo.toml",
  "src/backend/Cargo.toml",
];
/** 那几份里 `guard-core = …` 依赖行的总数（恒等计数：monitor · 文件窗口 · 后端 · creds-core · win-path-core · platform-core · cmd-wire · life-core · pidwatch-core · copy-table · relay-route-core 各一）。 */
const GUARD_CORE_DEP_LINES = 11;

const CRATES_ROOT = "src/common";

// ─────────────────────────────── 抽取 ───────────────────────────────

/** 盘上 `crates/<名>/src/**` 的生产 `.rs`，按 crate 分组。 */
function rsByCrate(): Map<string, string[]> {
  const out = new Map<string, string[]>();
  for (const s of productionRsFiles(CRATES_ROOT)) {
    const m = new RegExp(`^${CRATES_ROOT}/([^/]+)/src/`).exec(s.file);
    if (!m) continue;
    const code = stripComments(s.text, "rust");
    out.set(m[1], [...(out.get(m[1]) ?? []), code]);
  }
  return out;
}

/** 一个 crate 生产段的 `pub fn` / `pub const` / `pub static` 名字（`pub(crate)` 等不算）。 */
function pubItems(codes: string[]): string[] {
  const names = new Set<string>();
  for (const code of codes) {
    for (const m of code.matchAll(/^\s*pub\s+(?:const\s+|async\s+)?fn\s+([A-Za-z_][A-Za-z0-9_]*)/gm)) names.add(m[1]);
    for (const m of code.matchAll(/^\s*pub\s+(?:const|static)\s+([A-Za-z_][A-Za-z0-9_]*)\s*:/gm)) names.add(m[1]);
  }
  return [...names].sort();
}

/** 在剥过注释的代码里数 `fn <名>` 出现几次。 */
function rustFnCount(file: string, name: string): number {
  const code = stripComments(readFileSync(resolve(REPO_ROOT, file), "utf8"), "rust");
  return code.match(new RegExp(`\\bfn\\s+${name}\\b`, "g"))?.length ?? 0;
}

/** TS 定义：`function X` / `const|let|var|class X`。 */
function tsDefCount(code: string, name: string): number {
  return (
    code.match(new RegExp(`(?:\\bfunction\\s+${name}\\b|\\b(?:const|let|var|class)\\s+${name}\\b)`, "g"))?.length ?? 0
  );
}

function substrCount(hay: string, needle: string): number {
  let n = 0;
  for (let i = hay.indexOf(needle); i >= 0; i = hay.indexOf(needle, i + needle.length)) n++;
  return n;
}

/** `[section]` 下的 `guard-core = …` 行，逐行报出所在节。 */
function guardCoreDepSections(toml: string): string[] {
  const out: string[] = [];
  let section = "";
  for (const line of toml.split("\n")) {
    const h = /^\s*\[([^\]]+)\]/.exec(line);
    if (h) section = h[1];
    else if (/^\s*guard-core\s*=/.test(line)) out.push(section);
  }
  return out;
}

/**
 * 一份（剥过注释的）TS 里从某个模块 import / re-export 进来的名字：`import { a, b as c, type T } from "…"` ·
 * `import type { T } from "…"` · `export { x } from "…"` · `export type { T } from "…"`。回 `[模块串, 名字]` 对。
 */
function importedNames(code: string): [string, string][] {
  const out: [string, string][] = [];
  for (const m of code.matchAll(/\b(?:import|export)\s+(?:type\s+)?\{([^}]*)\}\s*from\s*["']([^"']+)["']/g)) {
    for (const raw of m[1].split(",")) {
      const name = raw.trim().replace(/^type\s+/, "").split(/\s+as\s+/)[0].trim();
      if (name) out.push([m[2], name]);
    }
  }
  return out;
}

/** `from` 那个模块串（相对 `file`）落到哪份仓内文件（去掉 `.ts` 后缀比）。 */
function resolvesTo(file: string, spec: string, target: string): boolean {
  if (!spec.startsWith(".")) return false;
  const joined = posix.normalize(posix.join(posix.dirname(file), spec)).replace(/\.ts$/, "");
  return joined === target.replace(/\.ts$/, "");
}

/**
 * ⑥ 在对拍测试的代码里找的那一截：`via` 路径的末两段（`__fixtures__/accounts.golden.json` · `control/payload.rs`）；
 * 文件名太泛（`lib.rs` / `mod.rs` / `main.rs`）时取末三段（`copy-core/src/lib.rs`）。
 * 用后缀不用全路径：Rust 侧读金样常是 `include_str!("../../__fixtures__/…")` 这种相对写法。
 */
function viaNeedle(via: string): string {
  const seg = via.split("/");
  const k = /^(lib|mod|main)\.rs$/.test(seg[seg.length - 1] ?? "") ? 3 : 2;
  return seg.slice(-k).join("/");
}

/** 剥过注释的 Rust 生产文件文本（`/` 结尾 ⇒ 那个目录下全部生产 `.rs` 接起来）。 */
function rustCode(file: string): string {
  if (file.endsWith("/")) return productionRsFiles(file.slice(0, -1)).map((s) => stripComments(s.text, "rust")).join("\n");
  return stripComments(readFileSync(resolve(REPO_ROOT, file), "utf8"), "rust");
}

// ─────────────────────────────── 判据 ───────────────────────────────

describe("DUP1 判定只有一个家", () => {
  const byCrate = rsByCrate();
  const ts = productionTsFiles("src").map((s) => ({ file: s.file, code: stripComments(s.text, "ts") }));
  const tsAll = ts.map((s) => s.code).join("\n");
  const tsByFile = new Map(ts.map((s) => [s.file, s.code]));

  it("① 人群两向：盘上 `src/common/` 各 crate 的 pub 项 == 登记表（逐 crate）", () => {
    // 人群是 `src/common/` 下的全部 crate（D5：从文件系统全集来）—— 按 `*-core` 后缀筛的话，`deploy-contract` 会静默出列。
    const diskCrates = [...byCrate.keys()].sort();
    nonEmpty(diskCrates);
    expect(diskCrates, "盘上 `src/common/` 的 crate 集合 ≠ 登记表 crate 集合 ∪ {guard-core}").toEqual(
      [...Object.keys(CORE_ITEMS), TEST_INFRA_CRATE].sort(),
    );
    const diff: string[] = [];
    for (const [crate, items] of Object.entries(CORE_ITEMS)) {
      const disk = pubItems(byCrate.get(crate) ?? []);
      const reg = Object.keys(items).sort();
      for (const d of disk) if (!reg.includes(d)) diff.push(`${crate}::${d} 在盘上、没登记（TS 里有没有它的孪生？）`);
      for (const r of reg) if (!disk.includes(r)) diff.push(`${crate}::${r} 登记了、盘上没有（改名 / 删了）`);
    }
    expect(diff).toEqual([]);
  });

  it("① guard-core 只作 dev 依赖（它被整 crate 排出人群的依据）", () => {
    const tomls = [
      ...CARGO_TOMLS_TOP,
      ...[...byCrate.keys()].map((c) => `${CRATES_ROOT}/${c}/Cargo.toml`),
    ];
    const lines = tomls.flatMap((f) =>
      guardCoreDepSections(readFileSync(resolve(REPO_ROOT, f), "utf8")).map((sec) => ({ f, sec })),
    );
    expect(lines.length, "guard-core 依赖行的条数变了（恒等计数：多了 / 少了谁？）").toBe(GUARD_CORE_DEP_LINES);
    expect(
      lines.filter((l) => l.sec !== "dev-dependencies").map((l) => `${l.f} [${l.sec}]`),
      "guard-core 进了生产依赖 —— 它不再只是测试基础设施，得回到人群里逐项登记",
    ).toEqual([]);
  });

  it("② 登记表自身两向：CORE_ITEMS ⇄ homes，路径住址真的在", () => {
    const bad: string[] = [];
    for (const [crate, items] of Object.entries(CORE_ITEMS)) {
      for (const [item, entry] of Object.entries(items)) {
        if (entry === NONE) continue;
        const j = JUDGMENTS[entry];
        if (!j) bad.push(`${crate}::${item} 指向不存在的 ${entry}`);
        else if (!j.homes.includes(`${crate}::${item}`)) bad.push(`${crate}::${item} → ${entry}，但 ${entry}.homes 没列它`);
      }
    }
    for (const [id, j] of Object.entries(JUDGMENTS)) {
      nonEmpty(j.homes);
      for (const h of j.homes) {
        const [where, name] = [h.slice(0, h.lastIndexOf("::")), h.slice(h.lastIndexOf("::") + 2)];
        if (where.endsWith(".rs")) {
          const n = rustFnCount(where, name);
          if (n !== 1) bad.push(`${id}：${where} 里 \`fn ${name}\` 出现 ${n} 次（要恰好 1）`);
        } else if (CORE_ITEMS[where]?.[name] !== id) {
          bad.push(`${id}：${h} 不在 CORE_ITEMS 里、或没指回 ${id}`);
        }
      }
    }
    expect(bad).toEqual([]);
  });

  it("③ TS 侧对登记名：zero 行零实现，open 行恰如登记（自退役）", () => {
    const bad: string[] = [];
    for (const [id, j] of Object.entries(JUDGMENTS)) {
      if (j.status === "open" && !(j.owner && j.why)) bad.push(`${id} 是 open，但没写 owner / why`);
      if ((j.status === "zero" || j.status === "generated") && j.needles.some((n) => n.count !== 0)) {
        bad.push(`${id} 是 ${j.status}，手写规则的指纹登记数必须是 0`);
      }
      if (j.status === "generated" && !(j.gen && j.parity)) bad.push(`${id} 是 generated，但没写 gen / parity`);
      if (j.status === "mirror" && !(j.parity && j.why && DESIGN_ADDRESS.test(j.why))) {
        bad.push(`${id} 是 mirror，但没写 parity，或 why 没点出要求（INVARIANTS §N · 逐字引的「…」）`);
      }
      if (j.status !== "generated" && j.gen) bad.push(`${id} 不是 generated，却写了 gen`);
      for (const d of j.defs) {
        const n = tsDefCount(tsAll, d);
        const want = j.status === "zero" ? 0 : 1;
        if (n !== want) bad.push(`${id}（${j.status}）：TS 生产段里 \`${d}\` 定义 ${n} 处（要 ${want}）`);
      }
      for (const d of j.gone ?? []) {
        const n = tsDefCount(tsAll, d);
        if (n !== 0) bad.push(`${id}：已删的孪生 \`${d}\` 又在 TS 生产段里定义了 ${n} 处`);
      }
      for (const nd of j.needles) {
        const hay = nd.file ? (tsByFile.get(nd.file) ?? "") : tsAll;
        if (nd.file && !tsByFile.has(nd.file)) bad.push(`${id}：指纹点着 ${nd.file}，它不在扫到的生产文件里`);
        const n = substrCount(hay, nd.text);
        if (n !== nd.count) bad.push(`${id}（${j.status}）：指纹 ${JSON.stringify(nd.text)} 命中 ${n} 次（登记 ${nd.count}）`);
      }
    }
    expect(
      bad,
      "zero 行出红 ⇒ TS 里又长出了那条判定的一份；open 行出红 ⇒ 孪生已经没了（翻成 zero）或多了一份。",
    ).toEqual([]);
  });

  it("③b mirror 行 ＝ 规矩那条例外登的名单（两向相等）", () => {
    const mirrors = (Object.entries(JUDGMENTS) as [JudgmentId, Judgment][])
      .filter(([, j]) => j.status === "mirror")
      .map(([id]) => id)
      .sort();
    expect(mirrors, "多出来的 ⇒ 不在例外里的孪生（删掉它，或翻 zero / generated）；少了的 ⇒ 名单跟着减").toEqual([...MIRROR_EXCEPTIONS].sort());
  });

  it("⑤ generated 行：生成物真的导出那几个名字 · 生产 TS 里读它们的文件 == 登记（两向）", () => {
    const bad: string[] = [];
    let seen = 0;
    for (const [id, j] of Object.entries(JUDGMENTS)) {
      if (!j.gen) continue;
      seen++;
      const genPath = resolve(REPO_ROOT, j.gen.file);
      if (!existsSync(genPath)) {
        bad.push(`${id}：生成物 ${j.gen.file} 不在盘上`);
        continue;
      }
      const genCode = readFileSync(genPath, "utf8");
      for (const e of j.gen.exports) {
        if (!new RegExp(`\\bexport\\s+(?:const|function|type)\\s+${e}\\b`).test(genCode)) {
          bad.push(`${id}：生成物 ${j.gen.file} 没导出 ${e}（生成器漂了，或登记错名）`);
        }
      }
      const readers = ts
        .filter((f) => importedNames(f.code).some(([spec, n]) => j.gen!.exports.includes(n) && resolvesTo(f.file, spec, j.gen!.file)))
        .map((f) => f.file)
        .sort();
      const want = [...j.gen.importers].sort();
      for (const r of readers) if (!want.includes(r)) bad.push(`${id}：${r} 读了生成物里这条规则，没登记`);
      for (const w of want) if (!readers.includes(w)) bad.push(`${id}：登记 ${w} 读生成物，它没读（薄壳没接上，或又手写了一份）`);
    }
    expect(seen, "一条 generated 行都没有 —— 本条零命中地绿").toBeGreaterThan(0);
    expect(bad).toEqual([]);
  });

  it("⑥ generated / mirror 行：对拍接着线（via 在盘上，每个对拍测试都在、都在**代码里**提到它）", () => {
    const bad: string[] = [];
    let seen = 0;
    for (const [id, j] of Object.entries(JUDGMENTS)) {
      if (!j.parity) continue;
      seen++;
      if (!existsSync(resolve(REPO_ROOT, j.parity.via))) bad.push(`${id}：对拍的对象 ${j.parity.via} 不在盘上`);
      nonEmpty(j.parity.tests);
      for (const t of j.parity.tests) {
        const p = resolve(REPO_ROOT, t);
        if (!existsSync(p)) bad.push(`${id}：对拍测试 ${t} 不在盘上`);
        // 剥掉注释再找：只在注释里提到金样的文件不算对拍（它没读它）。字符串留着 —— 读金样的那一句就是一个路径串。
        else if (!stripComments(readFileSync(p, "utf8"), t.endsWith(".rs") ? "rust" : "ts").includes(viaNeedle(j.parity.via))) {
          bad.push(`${id}：对拍测试 ${t} 的代码里没提到 ${viaNeedle(j.parity.via)}（只在注释里提到不算；线断了）`);
        }
      }
    }
    expect(seen, "一条带 parity 的行都没有 —— 本条零命中地绿").toBeGreaterThan(0);
    expect(bad).toEqual([]);
  });

  it("⑦ Rust 内部并家之后不许长回来（rustGone 零处 fn · rustNeedles 恒等计数）", () => {
    const bad: string[] = [];
    for (const [id, j] of Object.entries(JUDGMENTS)) {
      for (const g of j.rustGone ?? []) {
        const [file, name] = [g.slice(0, g.lastIndexOf("::")), g.slice(g.lastIndexOf("::") + 2)];
        const n = rustFnCount(file, name);
        if (n !== 0) bad.push(`${id}：并掉的那一份 ${file} 里 \`fn ${name}\` 又出现了 ${n} 处`);
      }
      for (const rn of j.rustNeedles ?? []) {
        const n = substrCount(rustCode(rn.file), rn.text);
        if (n !== rn.count) bad.push(`${id}：${rn.file} 里指纹 ${JSON.stringify(rn.text)} 命中 ${n} 次（登记 ${rn.count}）`);
      }
    }
    expect(bad).toEqual([]);
  });

  it("④ 反空真：探测器对每一个登记名 / 指纹都真的认得出来（阳性对照不靠 open 行在不在）", () => {
    // ③ 的 zero 行是「零命中」—— 探测器若对某个名字 / 指纹根本认不出来，那一行恒绿。
    // ⇒ 每个登记名各造一份最小定义、每根指纹各夹进一段代码，喂给同一个探测器，必须恰好抓到一次。
    const blind: string[] = [];
    for (const [id, j] of Object.entries(JUDGMENTS)) {
      for (const d of [...j.defs, ...(j.gone ?? [])]) {
        for (const form of [`export function ${d}(x: string) {}`, `const ${d} = 1;`]) {
          if (tsDefCount(`let a = 0;\n${form}\nlet b = 0;`, d) !== 1) blind.push(`${id}：认不出 ${JSON.stringify(form)}`);
        }
      }
      for (const nd of j.needles) {
        if (substrCount(`x(${nd.text})y`, nd.text) !== 1) blind.push(`${id}：认不出指纹 ${JSON.stringify(nd.text)}`);
      }
    }
    expect(blind).toEqual([]);
    // 剥注释别剥过头：一个已知还在的定义得剩在代码里（`copyText` 是全部界面文字的出口，删不掉）。
    expect(tsDefCount(tsAll, "copyText"), "剥完注释连 copyText 的定义都没了 —— 剥过头，③ 会零命中地绿").toBe(1);
    // ⑤ 的 import 抽取器：四种写法各认得出、别的模块不算（它瞎了 ⇒ importers 两向在空集上成立）。
    const snippet = [
      'import { a, b as c } from "./generated/judgment-rules";',
      'import type { T } from "../generated/judgment-rules.ts";',
      'export type { U } from "./generated/judgment-rules";',
      'import { z } from "./elsewhere";',
    ].join("\n");
    expect(importedNames(snippet)).toEqual([
      ["./generated/judgment-rules", "a"],
      ["./generated/judgment-rules", "b"],
      ["../generated/judgment-rules.ts", "T"],
      ["./generated/judgment-rules", "U"],
      ["./elsewhere", "z"],
    ]);
    expect(resolvesTo("src/frontend/ui/x.ts", "./generated/judgment-rules", "src/frontend/ui/generated/judgment-rules.ts")).toBe(true);
    expect(resolvesTo("src/frontend/ui/settings/y.ts", "../generated/judgment-rules.ts", "src/frontend/ui/generated/judgment-rules.ts")).toBe(true);
    expect(resolvesTo("src/frontend/ui/x.ts", "./elsewhere", "src/frontend/ui/generated/judgment-rules.ts")).toBe(false);
    // ⑥ 的「代码里提到」：注释里的提及剥掉、字符串里的留着（两种语言各一格）。
    expect(stripComments('// 读 accounts.golden.json\nlet x = 1;', "rust").includes("accounts.golden.json")).toBe(false);
    expect(stripComments('let p = "tests/__fixtures__/accounts.golden.json";', "rust").includes("accounts.golden.json")).toBe(true);
    expect(stripComments('/** accounts.golden.json */\nconst x = 1;', "ts").includes("accounts.golden.json")).toBe(false);
    expect(stripComments('readFileSync("tests/__fixtures__/accounts.golden.json")', "ts").includes("accounts.golden.json")).toBe(true);
    expect(viaNeedle("tests/__fixtures__/accounts.golden.json")).toBe("__fixtures__/accounts.golden.json");
    expect(viaNeedle("src/common/copy-core/src/lib.rs")).toBe("copy-core/src/lib.rs");
    // `mirror` 的要求形状：认得出两种、认不出空话。
    expect(DESIGN_ADDRESS.test("「失败要显式、归因要准确」")).toBe(true);
    expect(DESIGN_ADDRESS.test("INVARIANTS §47")).toBe(true);
    expect(DESIGN_ADDRESS.test("当时拍板")).toBe(false);
  });
});
