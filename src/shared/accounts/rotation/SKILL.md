---
name: ccm-rotation
description: cc-monitor 的账号轮换（第五版）的用法与策略编写。后端提供基础能力（每个账号的状态、热切换、暂停发送、何时调用策略决策、推演、策略出错时按账号列表选取）；「该用哪个账号、何时切换」全部由策略决定。策略是一份普通的 Rhai 文件：文件名即标题，开头的注释是说明，接着是头部（策略自己的设置及设置声明），代码中有一个 `decide(pool)` 函数，每次决策为池中每个会话分配账号。本 skill 介绍命令、策略文件的接口与函数库 `lib`、如何试运行和推演、如何安装。本 skill 不存储策略，也不常驻运行任何程序。适用于——「写一份轮换策略」「按某某办法切换账号」「改轮换的设置」「这个会话为什么切换到这个账号」「试运行 / 推演一下」「安装一份策略」。
---

# 账号轮换：基础能力与策略

概括：**后端本身不决定如何切换账号。** 权重、权重容差、强制切换阈值、用量上限、耗尽后启用、启用延迟、单次用量上限，都是策略文件中的设置，由策略自己的代码解释（函数库 `lib` 只提供计算上限、余量、排序、推演这类只计算、不做决定的函数）。不随安装包附带策略：策略文件都由用户提供（自己编写、让 AI 按本 skill 编写，或升级时由旧配置转换而来）；未选择策略的会话不轮换，始终使用启动会话时的账号。

本 skill 不存储策略，不替用户保存草稿，也不常驻运行任何程序；修改 `rotation.json` 与策略目录只能通过第 2 节的命令。

## 1. 后端提供什么

- **状态**：每个账号读数中的每个窗口（键为额度行的窗口键：`5h`、`7d`、`30d` 等；按模型区分的 7 天额度合并为一个 `7d` 字段）的用量、重置时刻、窗口时长、用量增长速度（从额度记录中测得，测不到则为空）、被拒截止时刻、登录状态、超额状态。
- **决策**：一台机器上某种 agent 类型的、启用了轮换的活跃会话组成一个轮换池；策略每次决策为每个会话返回「当前按什么顺序使用账号」（`plan`），后端为每个会话选取其中第一个实际可发送的账号；与当前使用的账号不同时执行热切换（会话不重启）；没有可用账号时暂停发送（向 agent 返回它自己额度用满时的那种响应），直到策略给出的时刻。
- **何时决策**：只在特定事件发生时决策，结果缓存到下一个事件：请求被拒、额度用满、需要登录、窗口重置、池成员变化、设置或已加载的策略变化、手动操作、策略预约的时刻（`wake.at`）、策略预约的读数（`wake.when`）。两个事件之间不调用策略；池中多个会话同时需要账号时也只决策一次。
- **用户手动拖拽的顺序**：到策略判定该切换时优先使用（策略当前未列出的账号跳过）。
- **策略出错时**：策略编译失败、运行出错、超时、返回值形状不对，或使用了旧的 ctx 写法 ⇒ 当前账号可发送就继续使用，否则按设置中账号列表的顺序选取第一个可发送的账号；头部中当前上限为 0 的账号（该账号单独设置的，或总体 `caps` 中某个窗口当前为 0）不会被选中，正在使用的账号上限为 0 时也会被切走；界面上提示「策略出错」并给出行号。

## 2. 命令

都通过 `~/.cc-monitor/bin/ccm -- --<命令>` 调用：参数从 stdin 读取一段 JSON，stdout 输出一行 JSON。

<!-- 命令：rotation-*（生成物：照 `ccm -- --commands` 现打，勿手改；重打见 `tests/backend/stream/catalog_tests.rs`） -->
- `ccm -- --rotation-facts`：每个账号当前的状态信息。参数 `RotationFactsReq`
- `ccm -- --rotation-try`：试跑一份策略。参数 `RotationTryReq`
- `ccm -- --rotation-strategies`：策略目录。参数 `RotationStrategiesReq`
- `ccm -- --rotation-view`：一个会话 · 一份策略 · 本机某类 agent 账号池当前的轮换状态。参数 `RotationViewReq`
- `ccm -- --rotation-settings`：改一份策略的设置。参数 `RotationSettingsReq`
- `ccm -- --rotation-plan`：本机使用的策略。参数 `RotationPlanReq`
- `ccm -- --rotation-join`：会话进哪个池子。参数 `RotationJoinReq`
- `ccm -- --rotation-temp`：会话侧的临时动作。参数 `RotationTempReq`
- `ccm -- --rotation-use-now`：立即使用该账号。参数 `RotationUseNowReq`
- `ccm -- --rotation-strategy-add`：加一份策略。参数 `RotationStrategyAddReq`
- `ccm -- --rotation-strategy-copy`：复制一份策略。参数 `RotationStrategyCopyReq`
- `ccm -- --rotation-strategy-rename`：重命名策略。参数 `RotationStrategyRenameReq`
- `ccm -- --rotation-strategy-delete`：删一份策略。参数 `RotationStrategyDeleteReq`
- `ccm -- --rotation-strategy-tz`：给策略设时区。参数 `RotationStrategyTzReq`
- `ccm -- --rotation-strategy-rewrite`：照编辑器重写一份策略。参数 `RotationStrategyRewriteReq`

```ts
type AgentKind = string;
type RotEdit = { "set": { key: string, row?: number, v: unknown, } } | { "reset": { key: string, row?: number, } } | { "seg": { key: string, row?: number, window: string, at?: number, seg?: RotSeg, } } | { "same": { key: string, row?: number, window: string, same: boolean, } } | { "move": { from: number, to: number, } } | { "add": { account: string, } } | { "remove": { row: number, } } | { "prune": Record<symbol, never> };
type RotJoin = "machine" | { "own": string };
type RotSeg = { from: string, to: string, v: number, };
type RotTarget = { sid: string, } | { strategy: string, } | { pool: AgentKind | null, };
type RotTempOp = { "move": { account: string, to: number, } } | "clear" | { "off": { account: string, off: boolean, } };
type RotationFactsReq = { 
/**
 * agent 类型（线上的 kind）；缺省 ⇒ 有账号库的 agent 类型。
 */
agent?: AgentKind, };
type RotationJoinReq = { sid: string, pool: RotJoin | null, };
type RotationPlanReq = { strategy: string | null, };
type RotationSettingsReq = { strategy: string, edit: RotEdit, ifRev: string, };
type RotationStrategiesReq = Record<symbol, never>;
type RotationStrategyAddReq = { 
/**
 * 一份策略文件的原文（说明 ＋ 文件头 ＋ 代码）：从文件添加；缺省 ⇒ 新建（按编辑器当前版本，账号列表 ＝ 账号库的全部账号，时区 ＝ 本机时区）。
 */
source?: string, 
/**
 * 保存的文件名（＝ 标题）。
 */
name: string, };
type RotationStrategyCopyReq = { id: string, name: string, };
type RotationStrategyDeleteReq = { id: string, };
type RotationStrategyRenameReq = { id: string, name: string, ifRev: string, };
type RotationStrategyRewriteReq = { id: string, ifRev: string, };
type RotationStrategyTzReq = { id: string, tz: string, ifRev: string, };
type RotationTempReq = { sid: string, op: RotTempOp, };
type RotationTryReq = { 
/**
 * 一份策略文件的原文（文件头 ＋ 代码）。
 */
source: string, 
/**
 * 替换文件头中的设置（结构由该策略自己定义；缺省 ⇒ 使用文件头中的）。
 */
settings?: unknown, 
/**
 * 启动会话所用的账号（缺省 ⇒ 事实中的第一个账号）。
 */
start?: string, 
/**
 * 当前使用的账号（缺省 ⇒ 启动会话所用的账号）。
 */
current?: string, 
/**
 * 临时条目。
 */
temp: Array<string>, 
/**
 * 向后推演的小时数（1–48，缺省 ⇒ 12）。
 */
hours?: number, 
/**
 * 试运行「现在用这个账号」：可以发送（只有用满 · 需登录这类情况才阻止，本地记录的被拒不阻止）⇒ 判定的是切换过去、放到拖动顺序最前之后的结果；不可用 ⇒ `useNowRefused` 带上恢复时间。
 */
useNow?: string, 
/**
 * agent 类型（缺省 ⇒ 有账号库的 agent 类型）。
 */
agent?: AgentKind, 
/**
 * 用本机该 agent 类型当前的池（账本中活动的、已加入池的会话）判定一次、对整个池推演；池中没有任何会话 ⇒ 按本请求描述的那条试运行会话。
 */
pool?: AgentKind, };
type RotationUseNowReq = { sid: string, account: string, };
type RotationViewReq = { target: RotTarget, 
/**
 * 设置页形态向后推演的小时数（1–48，缺省 ⇒ 12）；会话形态不绘制推演，忽略此字段。
 */
hours?: number, 
/**
 * 账号切换记录只取最近几条（缺省 ⇒ 全部）；给出 ⇒ 响应带 `logPage`。
 */
limit?: number, 
/**
 * `true` ⇒ 账号切换记录的 `saw` 只给出与前一条相比有变化的账号（按 `book::log_tail`）；缺省 · `false` ⇒ 全部。
 */
sawChanged?: boolean, };
```
<!-- /命令 -->

以下几点无法从类型定义中看出：
- 本机同一时刻只加载一份策略：选择策略时加载它（代码 ＋ 设置 ＋ 版本），之后文件再修改不会自动跟进；需要再次加载新版本（对同一份策略再执行一次 `--rotation-plan`）。未加载策略 ⇒ 本机不轮换；已加载 ⇒ 新会话加入轮换池并按它决策（以 `--no-rotation` 启动的会话不加入）。
- 查看会话（`target: {sid}`）⇒ 按本机已加载的那份副本，不含推演；排序 `lineup` 每个账号一行，`group` 取值：`use` 正在使用、`next` 接下来使用、`out` 当前不可用、`off` 暂不使用；`state` 第二个字段在可推算时带「约 HH:MM」。查看策略（`target: {strategy}`）⇒ 按文件当前内容：每个字段的值及其来源（单独设置、沿用总体、默认值）、每个账号的状态、本次决策、推演 `timeline`（`hours` 只作用于推演）。
- 切换账号记录 `log` 较长：查询会话时传 `limit` 只取最近几条，响应带 `logPage`：`total` 为总条数（`exact` 为假 ⇒ 记录已达保留上限，更早的可能已丢弃，`total` 是下界）；`next` 为继续获取更早一页时要传的 `limit`（`null` ⇒ 已到最早一条）。不传 `limit` ⇒ 返回完整记录，不带 `logPage`。
- 修改设置每次只做一项修改：`seg` 中同时给出 `at` 和 `seg` ⇒ 修改第 `at` 段，只给 `at` ⇒ 删除该段，只给 `seg` ⇒ 新增一段；`same` ⇒ 后面的窗口沿用第一个窗口的设置 / 单独设置。按声明修改并校验后立即保存为新版本（只重写头部，说明和代码一个字都不改）。
- 临时操作只影响该会话，不修改策略：`move` 把一行移到第 `to` 位（第 0 位 ＝ 立即使用该账号）；`"clear"` 清除手动拖拽的顺序；`off` 暂不使用某个账号。立即切换账号只按状态拦截（未登录、缺少 API key、额度用满）；本地记录的被拒不拦截：它只作为自动选择账号的参考，请求发出后上游会再次给出结果。
- 策略文件：重命名时，引用它的会话与「本机用」的设置随之更新；有活跃会话正在使用或是本机正在使用的策略 ⇒ 不能删除；修改时区只替换设置块中的 `tz`。名称：1–32 个字符，可用字母、数字（含中文）及 ` -_·()（）+`；已有同名策略 ⇒ `bad_args`。
- 试运行用一份源码按当前状态决策一次并向后推演，不写入磁盘，也不切换账号。

## 3. 策略文件

`~/.cc-monitor/strategies/<标题>.rhai`：**标题即文件名**（去掉 `.rhai`，同时也是 ID）。文件分为三部分：

```rhai
// 只在额度用满或请求被拒时切换账号，切换到账号列表中第一个在额度作废前仍能容纳用量的账号。

/*--- rotation
{ "format": 5, "tz": "Asia/Shanghai",
  "settings": { "caps": {"5h": [{"from": 0, "to": 1440, "v": 90}]},
                "accounts": [{"id": "work"}, {"id": "lab"}, {"id": "team"}] },
  "form": [ {"key": "caps", "kind": "daySegments", "scope": "each", "inherit": true, "label": {"zh": "用量上限"},
             "help": {"zh": "账号各窗口用量的上限，可按时段分段"}, "windows": ["5h", "7d"], "default": 100} ] }
---*/

fn decide(pool) {
  let want = [];
  for r in pool.settings.accounts { want.push(r.id); }
  let caps = if pool.sessions.len() > 0 { pool.sessions[0].caps } else { #{} };
  let res = lib::share(pool, want, caps, ());
  let plan = #{}; let why = #{};
  for s in pool.sessions { if !s.once { plan[s.sid] = res[s.sid].order; why[s.sid] = res[s.sid].why; } }
  #{ plan: plan, guest: want, why: why }
}
```

- **说明**：文件开头连续的 `//` 行（直到第一行不以 `//` 开头为止；去掉行首的 `// `，空的 `//` 行表示分段）。界面只显示说明，不修改它。说明只讲如何排序、如何切换，**不写设置的值**（值在设置中，界面一改说明就过时了）。
- **头部**（`/*--- rotation … ---*/`）：`format`、`tz`、`settings`、`form`。头部中**没有** `name`、`line`（写了 ⇒ 无法解析、形状不对）。后端保存设置时只重写这一块，说明和代码一个字节都不改。
- `settings`：该策略自己的设置，形状由策略自己定义；账号列表固定放在 `settings.accounts`，**账号列表的顺序就是默认优先级**。
- `form`：设置的显示方式与校验方式。字段类型：`percent`、`minutes`、`toggle`、`choice`、`daySegments`；`scope: all` 显示在总体设置中，`each` 显示在每个账号下（`inherit: true` ＝ 账号未单独设置时沿用总体设置）；`showIf: {key, v}` ＝ 指定字段（开关或单选）取该值时才显示；`daySegments` 的 `follow: true` ＝ 后面的窗口未单独设置时沿用第一个窗口；`lead` ＝ 数值字段前面的半句文字；选项的 `mark: {glyph} | {dashed: true}` ＝ 账号取该选项时在账号名旁显示的标记。`label` 用简短的正式名称，定义写在 `help` 中；不用第二人称，不写描述内部结构的文字。

**唯一入口 `decide(pool)`**：一台机器上某种 agent 类型的、启用了轮换的当前活跃会话组成一个轮换池，每次决策调用一次策略，为池中每个会话分配账号（只在事件发生时决策，两个事件之间不调用）。
- `pool`：`now`、`clock`（策略时区的本地分钟数）、`settings`、`memo`（上一次决策返回的，整个池一份，原样带回）、
  `accounts[{id, pos, kind, known, sendable, refusedUntil, weeklyLeftAtReset, windows}]`（只包含该池 agent 类型的账号；`known: false` ＝ 状态未知，此时 `windows` 为空表）；
  `windows` ＝ `#{窗口键: #{state, used, resets, seen, stale, rate, tokensPerPct, span, away}}`，账号的读数中有几个窗口就有几个字段（Claude 账号为 `"5h"`、`"7d"`，只有一个 30 天窗口的账号只有 `"30d"`）：`state` 只有 `open`、`closed`；`used` 当前用量（已过重置时刻 ⇒ 0）；`resets` 重置时刻（未开启 ⇒ `()`）；`span` 窗口时长（秒）；`rate` 用量速度（百分点 / 分钟）；`tokensPerPct` 1% 约合多少输入 token；`away` 池外负载（其他机器以及本机不在池中的会话对该窗口造成的用量，百分点 / 分钟）；`seen`、`stale` 最近一次读取时刻、读数是否已过时；5h 窗口另带 `windowGrid: #{step, up}`。
  `sessions[{sid, start, current, since, lastVoluntary, pinned, keep, temp, off, once, tried, pace, paceShort, spread, bins, inflight, context, writeExtra, ttl, grow, cached, caps}]`：`current` 当前使用的账号（新加入的会话为 `""`）；`lastVoluntary` 上一次主动切换的时刻；`pinned` 当前账号是手动选择的；`keep` 本次决策保留已固定的账号（由后端按状态判定：已固定、本次请求尚未尝试过它、未被设为暂不使用、可以发送；本地记录的被拒不影响指定的账号；后端执行时也按它保留）；`temp` 手动排列的顺序；`off` 暂不使用的账号；`once` 一次性会话（`-p`，不参与分配，从 `guest` 中选取）；`tried` 本次请求已尝试过的账号；`pace` 用量速度（折合输入 token / 分钟）；`spread` 波动程度 σ/μ；`context` 上下文；`cached{账号: {until, tokens}}`（`until` 是 Rhai 的关键字，需写成 `c["until"]`）；`caps{账号: {窗口键: 上限}}` 由后端按设置的分段算好的当前上限（先取账号单独设置的，再取总体设置；`{start: true}` 那一行指该会话启动时的账号；未设置的窗口不列出，设置了分段但当前处于空档的窗口为 `()`）。测不到的字段 ⇒ `()`。策略中没有文件、网络、时钟和随机数；运算次数上限为一份 × min(成员数, 5)。
- 返回 `#{plan: #{sid: [账号…]}, guest?: [账号…], why?: #{sid: 原因}, note?: #{账号: 原因}, hold_until?: #{sid: 时刻}, wake?: #{at?, when: [#{acct, w, used_at_least}]}, memo?}`。后端为每个会话选取 `plan[sid]` 中第一个实际可发送的账号：**当前使用的账号排在第一位即表示不切换**；一个可用的都没有 ⇒ 暂停发送到 `hold_until`。原因为 `#{code, …数值}`（函数库返回的形式）或 `#{code: "text", text}`（策略自己写的一句话，最多 80 字）。`plan` 漏掉某个会话，或给出了其他 agent 类型的账号、该会话暂不使用的账号 ⇒ 只有该会话按账号列表选取；形状不对 ⇒ 指出是哪个字段，整个池按「策略出错时」处理。
- **旧写法**（`decide(ctx)`、只返回 `order`；`a.used.w5h` 这类写法）：编译时或返回时识别出来，报告「策略用的是旧的 ctx 写法」，按「策略出错时」处理。由编辑器保存的策略无需手动修改：`--rotation-strategy-rewrite {id, ifRev}` 用编辑器当前的版本替换说明与代码，头部中的设置值与时区保持不变（`ifRev` 不一致 ⇒ `stale`；设置与编辑器的字段不匹配 ⇒ `unfit`，文件不变，并说明是哪个账号的哪个字段、原因是什么）。
- 开窗不由策略负责：每次决策之后，后端按状态自行挑选账号（订阅账号、当前可发送、5 小时窗口未在计时；每个会话上限都为 0 的账号不选），用该账号发送一条最短的消息（与帧命令 `quota-warm` 使用同一套发送逻辑），同一账号 15 分钟内只成功发送一次。返回值中带 `warm` 不起作用。

**切换到哪个账号、何时切换**（常见写法，全部在策略自己的代码中）：
- 默认保留：当前账号可用就继续使用；额度用满、请求被拒、被设为暂不使用时才切换（被动切换）。按整个池算出账号的优先顺序 `want` 与每个账号当前的上限 `caps`，交给 `lib::share` 分配，就不会出现多个会话同时切换到同一个账号的情况。
- 主动切换：给 `lib::share` 一个门槛倍数 `k`：只有当继续保留会在推演范围内受阻、而切换到一个更早作废的账号所节省的量超过估计误差的 `k` 倍时才切换；每次决策最多切换一个会话，切换过的会话在缓存保留期内不再切换。作废时剩余的额度不计入节省（不为「先用快作废的额度」而切换）；整个池都供不上时，受阻量的估计误差大于节省量，不切换。
- 事件：用 `wake.at`（时刻）、`wake.when`（某账号某窗口的读数达到某个值）预约下一次决策；后端只在这些事件、窗口重置、请求被拒、池成员变化、设置变化时决策。

**函数库 `lib`**（只计算，不做决定）：
- 当前上限无需自己解析分段，直接用 `sessions[i].caps`；`next_edge(segs, clock)`、`segs_of(s, r, w)`：下一个分段边界、账号是单独设置还是沿用总体设置；`cap_of(s, r, w, lift, clock)`、`left_of(s, r, a, lift, clock)`、`has_quota(s, r, a, lift, clock)`：当前上限、余量、是否还有额度（`lift` ＝ 放开软上限）；
- `keys_of(a)`：该账号拥有的窗口键，按窗口时长从短到长排列；`used_of(a, w, now)`：该窗口当前的用量；`piece(a, caps, now)`：该账号当前可用的那份额度 `#{amt, exp, wk, open, long, w}`（余量、作废时刻、受更长窗口限制、是否开启、更长窗口中剩余最少的、受限的是哪个窗口）；
- `rank(ids, pri, close)`：按分数排序；`delay_start(prev, holds, now)`、`delay_over(start, minutes, now)`：启用延迟的起点（存入 `memo`）、是否已到时；`hold_from(s, rows, accts, ids, now, clock, extra)`：一个可用账号都没有时暂停到何时；
- `switch_cost(sess, id, now)`、`write_extra(sess)`、`usable(free, pace, tpp, minutes)`、`pace_bands(spread)`、`refills(…)`：切换账号时需要重写的缓存、写缓存倍数、一份额度在作废前能用掉多少、用量速度的分级、推演范围内将补充的额度；
- 原生函数（后端实现，参数与返回值的完整形状见 `lib.rhai` 末尾的注释）：
  - `room(pool, 账号, caps)`：该账号到作废时还能容纳多少（token），已扣除池外负载；无法确定 ⇒ `()`。
  - `demand(pool, sid, 截止时刻)`：该会话到截止时刻需要多少用量（token）；测不到用量速度 ⇒ 用池中的中位数。
  - `share(pool, want, caps, k)`：分配账号。默认保留（代码 `stay`）；但同一账号上保留的多个会话合计在作废前容纳不下 ⇒ 离开它时重写成本最低的会话先切走（按被动切换处理，其他账号都容纳不下的继续保留；只有一个会话的继续保留）；被动切换的（`forced`）与新加入的（`new`）按用量速度从大到小，各自分配到能容纳的账号中会话最少的那个（并列时按 `want` 的顺序），都容纳不下时分配到剩余最多的账号（`no_room`）；`k` 非空 ⇒ 每次决策最多主动切换一个会话（超过门槛为 `gain`、未超过为 `under_bar`，原因中带两种方案的代价与 `se`）。返回 `#{sid: #{order: [分配到的账号, 其余按 want 排列], why}}`。
  - `weigh(pool, 保留, 切换)`：对两种固定分配方案（`#{sid: 账号}`）分别推演，返回 `#{stay: #{stuck, rewrite, weekly, expire}, move: #{…}, gain, se}`：代价 ＝ 受阻 ＋ 重写 ＋ 周额度（`expire` 为作废时的剩余，只用于诊断）；`gain` ＝ 保留 − 切换；`se` ＝ √（三级用量速度的方差 ＋ 取整误差²），再与受阻量的 10% 取较大者；测不到 ⇒ `()`。
  - `rollout(pool, plan)`：整个池推演的原始数据（`plan.sid` 指定的会话的几种走法，其他会话按 `plan.assign` 留在各自的账号上），每种走法的每条路径一份 `#{stuck, rewrite, weekly, left}`；从未读到任何窗口的账号状态未知，列在 `unclear` 中（账号、`unread`），不对它推演，切换到它的走法返回 `()`；不计算代价，如何加权由调用方决定。

## 4. 安装与试运行

1. 写好源码，用 `--rotation-try {source}` 检查本次决策与推演是否正确；响应中 `decision.strategyError` 有值 ＝ 本次决策策略出错（运行出错、超时、返回值形状不对），本次按账号列表选取账号，该字段是原始错误信息，按它修改代码；
2. 用 `--rotation-strategy-add {source, name}` 安装到策略目录（文件名 ＝ 标题；无法解析 ⇒ `bad_strategy` 并带行号）；
3. 让本机改用该策略：`--rotation-plan {strategy}`（`null` ⇒ 本机不轮换；对同一份策略再设置一次 ＝ 加载新版本）；指定某个会话加入哪个轮换池：`--rotation-join {sid, pool}`（`null` 不轮换，`"machine"` 本机池，`{"own": 策略}` 单独一份：只有它一个成员的池，按该策略加载时的版本决策，再提交同一份 ＝ 加载新版本）。
