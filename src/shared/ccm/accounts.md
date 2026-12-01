<!-- 生成物，勿手改：由 tests/backend/protocol_doc_gen.rs 从代码生成。重新生成：在 src/backend 下运行 cargo test --lib -- protocol_doc_gen，再运行 bash tests/scripts/bless-golden.sh 拷回 -->

# accounts：命令参考

功能 `accounts` 登记的 39 条入方向命令，各字段由代码生成。

## 目录

- `quota-read`：本机的额度记录
- `quota-probe`：用指定账号查询一次额度
- `quota-warm`：激活一个账号的额度窗口
- `rotation-facts`：每个账号当前的状态信息
- `session-account`：本机若干会话所用的账号
- `rotation-try`：试跑一份策略
- `rotation-strategies`：策略目录
- `rotation-view`：一个会话 · 一份策略 · 本机某类 agent 账号池当前的轮换状态
- `rotation-settings`：改一份策略的设置
- `rotation-plan`：本机使用的策略
- `rotation-join`：会话进哪个池子
- `rotation-temp`：会话侧的临时动作
- `rotation-use-now`：立即使用该账号
- `rotation-strategy-add`：加一份策略
- `rotation-strategy-copy`：复制一份策略
- `rotation-strategy-rename`：重命名策略
- `rotation-strategy-delete`：删一份策略
- `rotation-strategy-tz`：给策略设时区
- `rotation-strategy-rewrite`：照编辑器重写一份策略
- `apikey-key-set`：为一个账号写入 key，写入后读回
- `accounts-list`：账号清单
- `machine-interrupts`：停 / 重启 / 更新 / 卸载一台的 cc-monitor 之前，会打断什么
- `accounts-init`：新建账号库
- `accounts-add`：新建一个账号
- `accounts-remove`：删除一个账号
- `accounts-set-default`：设置默认账号
- `accounts-repair`：修复账号库（幂等）
- `accounts-rollback`：按一份备份还原
- `accounts-verify`：校验账号库
- `accounts-login-cmd`：在终端中登录一个账号的命令行
- `accounts-mcp-read`：本机各账号共用的用户级 MCP 当前状态
- `accounts-mcp-remove`：从各账号共用的用户级 MCP 中删除一项
- `accounts-mcp-pick`：两边都修改过的条目使用哪个版本
- `accounts-mcp-sync`：停止 / 开启各账号之间的用户级 MCP 同步（定义与登录共用一个开关）
- `login-start`：在 app 中登录一个账号，或账号中的一个 MCP 服务器：启动该 agent 的登录子命令，返回登录链接（本连接断开时作业结束）
- `login-finish`：把粘贴回来的内容（登录页上的代码 · 浏览器回跳的地址）传给对应的登录作业，并等待该 agent 完成登录
- `login-out`：退出一个账号的登录（运行该 agent 声明的退出命令）
- `login-status`：查询一个账号是否已登录（运行该 agent 声明的状态命令）
- `login-cancel`：收一份登录作业

## 命令

请求与响应的信封、CLI 的调用方式与协议级错误码见同目录 [SKILL.md](SKILL.md) 的「信封与协议级码」一节。每条命令下方是其请求参数与响应由 Rust 生成的 TS 声明（连同引用到的类型）；多条命令共用的类型只在文末「共用类型」中出现一次。

#### `quota-read`

本机的额度记录。

不接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 接受 `view`（整个响应为 `quota_read`） · CLI：`ccm -- --quota-read` · 写入语义：只读（幂等，可安全重试）

请求参数 `QuotaReadReq` · 响应 `QuotaRead`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type QuotaAccount = { rows: Array<Array<QuotaCell>>, 
/**
 * 采样时间的说明（「采样于 12:03」）：不单独成行，出口放进该账号的悬停提示。
 */
sampled: Words, warm: QuotaWarm, agent: AgentKind, account: string, kind: QuotaKind, state: QuotaState, 
/**
 * 有窗口的数据过旧：该窗口最后一次读数距今超过其窗口长度的十分之一（只在后端 `facts::stale_after` 判定；与 `state` 叠加显示）。
 */
stale: boolean, 
/**
 * `5h` · `7d` 各一项（有数据才出现）。
 */
slots: Array<SlotShow>, login: LoginState, 
/**
 * 每个窗口按原名一项（`slots` 的两项保持不变：同一语义位的多个窗口合并为一项；这里每个窗口一项）；没有 ⇒ 缺省。
 */
windows?: Array<WindowShow>, 
/**
 * 该账号的用量项（状态栏按钮 · 切换账号下拉框 · 「下一个」项共用同一份）：由 `usage_of` 写入。
 */
usage: Usage, };
type QuotaCandidate = { agent: AgentKind, account: string, kind: QuotaKind, };
type QuotaNames = { slots: { [key in string]: Words }, };
type QuotaRead = { 
/**
 * 读取该文件的三种结果。
 */
state: QuotaReadState, 
/**
 * 仅在 `unreadable` 时出现：无法读取的原因（不含原始错误信息）。
 */
reason: string | null, 
/**
 * 仅在 `unreadable` 时出现：复制用的详情（时刻 · 机器 · 命令 · 错误码 · 原始信息；格式同失败响应）。
 */
detail: string | null, 
/**
 * 该文件的绝对路径（无法推断数据目录时为 `null`）。
 */
path: string | null, 
/**
 * 本机当前的 Unix 时间戳（秒）（界面计算「几分钟前读取」「距重置还有多久」均以本机时钟为准）。
 */
now: number, 
/**
 * 每个出过数据的账号一条，按 `(agent, account)` 排序（不按能否发送重排：额度一变就会重新读取，按状态排序会让卡片跳位）。
 */
accounts: Array<QuotaAccount>, 
/**
 * 账号库中有、但额度账中从未出过数据的账号。
 */
unseen: Array<QuotaUnseen>, 
/**
 * 切换账号 · 添加账号处的候选：出过数据的在前、未出过的在后，不含 `_`（`is_candidate`）。界面只按它显示，不另行拼接或过滤。
 */
candidates: Array<QuotaCandidate>, 
/**
 * 无法读取 / 没有任何账号 ⇒ 给出说明（`--text` 拼接文字时放在最前）；否则 `null`（`quota_rows::head_text`）。
 */
text: Words | null, 
/**
 * 位名表（出口显示位名只以此为准）。
 */
names: QuotaNames, 
/**
 * 「当前能否发送」两行的文字（用量页的结论 · 全部用满时的说明）；无法读取 / 没有任何账号 ⇒ `null`（此时看 `text`）。
 */
verdict: QuotaVerdict | null, };
type QuotaReadReq = Record<symbol, never>;
type QuotaReadState = "present" | "absent" | "unreadable";
type QuotaSource = "headers" | "usage";
type QuotaState = "ok" | "near" | "refused" | "overageInUse" | "unseen" | "resetSinceSeen";
type QuotaUnseen = { rows: Array<Array<QuotaCell>>, warm: QuotaWarm, agent: AgentKind, account: string, kind: QuotaKind, login: LoginState, 
/**
 * 用量项（未出过数据 ⇒ `5h —` / `按量`；写法与出过数据的账号相同，只是没有重置时间）。
 */
usage: QuotaUnseenUsage, };
type QuotaUnseenUsage = { slot?: string, window?: Words, value: Words, text: Words, tone: "plain" | "fail" | "warn", };
type QuotaVerdict = { text: string, sub: string | null, tone: "plain" | "fail" | "warn", };
type QuotaWarm = { act: QuotaWarmAct, at?: number, 
/**
 * `at` 的显示形式（`Warm::stamp`）。
 */
atText?: Words, 
/**
 * 这样处理的原因（「5h 83% ↻14:20」「被拒（7d）↻10-12 09:00」「无采样 · 发一句才知道」…）。
 */
text: Words, };
type QuotaWarmAct = "send" | "wait";
type WindowShow = { 
/**
 * 该 agent 类型的窗口名（`five_hour` · `seven_day` · `seven_day_<模型>` · …）。
 */
name: string, 
/**
 * 窗口键（`5h` · `7d` · `7d:<模型>`；轮换的上限 · 单段预算按它配置）；不算用量窗口的（超额）⇒ 缺省。
 */
key?: string, 
/**
 * 取整的百分比（已重置未计时 ⇒ 0）。
 */
pct?: number, 
/**
 * 重置时间；有值 ＝ 该窗口正在计时。
 */
resetsAt?: number, from: QuotaSource, 
/**
 * 该账号该窗口「1% ≈ 多少用量」（折合输入 token：各类 token 按该 agent 类型的价格比折算）：中继统计到的每次请求用量 ÷ 读数上涨的百分点数；
 * 无法测算（读数未变 · 样本太少 · 只有一次读数 · 测算跨度超过 7 天）⇒ 缺省。
 */
tokensPerPct?: number, 
/**
 * `tokens_per_pct` 格式化后的文字（`1% ≈ 2.1M`）；无法测算 ⇒ 缺省。
 */
perPctText?: string, 
/**
 * 该窗口的语气（`rows` 中更细窗口所在行的值按它着色）：用满 ⇒ `fail`；即将用满 ⇒ `warn`；否则 `plain`。
 */
tone: "plain" | "fail" | "warn", 
/**
 * 该窗口在该账号 `rows` 中的行号（手机计量条按该行绘制）；未成行（没有窗口键 · 没有数据）⇒ 缺省。
 */
row?: number, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `LoginState` · `QuotaCell` · `QuotaKind` · `SlotShow` · `Tone` · `Usage` · `Words`

错误码：`bad_args`

#### `quota-probe`

用指定账号查询一次额度。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 总期限上限 32 秒（带 `within_ms` / `--within-ms` 时收紧为该值减 2 秒） · CLI：`ccm -- --quota-probe` · 写入语义：动作（不自动重试）

请求参数 `QuotaProbeReq` · 响应 `Probed`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type ProbeFrom = "usage";
type ProbeState = "read" | "unreadable";
type Probed = { 
/**
 * 哪一家（同入参，线上的 kind）。
 */
agent: AgentKind, 
/**
 * 账号库里的号（同入参）。
 */
account: string, 
/**
 * 这份读数从哪来。
 */
from: ProbeFrom, 
/**
 * 这台此刻的 unix 秒。
 */
now: number, 
/**
 * 读得懂（已记进额度账）· 输出对不上（不猜、不写账）。
 */
state: ProbeState, 
/**
 * 只在 `unreadable` 时有：哪一处读不懂（英文诊断）；`read` ⇒ `null`。
 */
reason: string | null, 
/**
 * 读到的窗口（形状同 `reading.windows`）；`unreadable` ⇒ `[]`。
 */
windows: Array<QuotaWindow>, 
/**
 * 额度账那份文件的绝对路径（家推不出来时 `null`）。
 */
path: string | null, };
type QuotaProbeReq = { 
/**
 * 哪一家（线上的 kind）。
 */
agent: AgentKind, 
/**
 * 账号库里的号（配置目录末段；账号 0 是 `0`）。
 */
account: string, };
type QuotaWindow = { 
/**
 * 窗口名（那一家读法表里的值，如 5 小时 · 7 天）。
 */
name: string, 
/**
 * 已用比例（通常 0–1，可以超过 1）。
 */
used?: number, 
/**
 * 几点重置（unix 秒）。
 */
resetsAt?: number, 
/**
 * 越过了哪条预警线（比例）；没越过就没有。
 */
warnedAt?: number, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind`

错误码：`bad_args` · `child_timed_out` · `failed` · `io_failed` · `not_found` · `unsupported`

#### `quota-warm`

激活一个账号的额度窗口。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 总期限上限 125 秒（带 `within_ms` / `--within-ms` 时收紧为该值减 2 秒） · 仅在流上可用 · 写入语义：动作（不自动重试）

请求参数 `QuotaWarmReq` · 响应 `Warmed`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type QuotaWarmReq = { 
/**
 * 哪一家（线上的 kind）。
 */
agent: AgentKind, 
/**
 * 账号库里的号（配置目录末段；账号 0 是 `0`）。
 */
account: string, };
type WarmFailed = { 
/**
 * 没成的那一刻（unix 秒）。
 */
at: number, 
/**
 * 为什么没成（给人看的那一句）。
 */
why: Words, 
/**
 * 下层原话（起不来 · 退出码与它那一行；没有 ⇒ `null`）。
 */
raw: string | null, };
type Warmed = { 
/**
 * 哪一家（同入参）。
 */
agent: AgentKind, 
/**
 * 号（同入参）。
 */
account: string, 
/**
 * 这一趟真发了（`false` ＝ 15 分钟内发成过 · 正在发，照那一次答；没成的那一发不算，不挡这一趟）。
 */
sent: boolean, 
/**
 * 那一发发出的时刻（unix 秒）。
 */
at: number, 
/**
 * 回来的重置时刻（额度账里那个号的 5 小时窗；没读到 ⇒ `null`）。
 */
resets_at: number | null, 
/**
 * 这一趟之前最近那一发没成（几点 · 为什么）；之后发成过 · 从没没成过 ⇒ `null`。没成的那一发不占 15 分钟。
 */
failed: WarmFailed | null, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `Words`

错误码：`bad_args` · `child_timed_out` · `failed` · `io_failed` · `unsupported` · `unreadable`

#### `rotation-facts`

每个账号当前的状态信息。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --rotation-facts` · 写入语义：只读（幂等，可安全重试）

请求参数 `RotationFactsReq` · 响应 `RotationFactsReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type Fact = { 
/**
 * 路由的第 2 段。
 */
account: string, kind: QuotaKind, 
/**
 * 该账号拥有的每个窗口（只依据它自己回看期内的读数，不依据 agent 类型的声明、不补项；回看期内出现过、当前读数中未在计时的窗口记为未开启），按窗口长度从短到长；回看期内没有任何读数（无法确定）⇒ 空。
 */
windows: Array<WinFact>, login: LoginState, 
/**
 * 实际不可用 ⇒ 有值；可用 ⇒ 缺省。
 */
blocked?: FactBlocked, };
type RotationFactsReply = { 
/**
 * 本机当前时间（Unix 时间戳，秒）。
 */
now: number, 
/**
 * 按账号库的顺序。
 */
accounts: Array<Fact>, };
type RotationFactsReq = { 
/**
 * agent 类型（线上的 kind）；缺省 ⇒ 有账号库的 agent 类型。
 */
agent?: AgentKind, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `FactBlocked` · `FactWhy` · `LoginState` · `QuotaKind` · `WinFact`

错误码：`bad_args`

#### `session-account`

本机若干会话所用的账号。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --session-account` · 写入语义：只读（幂等，可安全重试）

请求参数 `SessionAccountReq` · 响应 `SessionAccounts`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type SessionAccountOf = { sid: string, product: SessionAccountReply, };
type SessionAccountReply = { 
/**
 * 账号名（头像据此取色；`_` ＝ 未指定账号）；未知 ⇒ `null`。
 */
account: string | null, 
/**
 * 按钮上的名字（账号名表中的叫法；未知 ⇒ 「未实时显示」）。
 */
name: string, 
/**
 * 在生成的类型中内联展开（不单独生成文件）。
 */
when: "now" | "last" | "unknown", 
/**
 * 轮换切换过账号 ⇒ 启动该会话时的账号（按钮前的 ⇄ · 悬停卡最后一行）；未切换过 ⇒ `null`。
 */
from: string | null, 
/**
 * 标签页悬停卡中的「账号 X」一行；账号未知 ⇒ `null`。
 */
accountLine: string | null, 
/**
 * 标签页悬停卡中的「从 X 切换过来」一行；未切换过 ⇒ `null`。
 */
fromLine: string | null, 
/**
 * 用量各项（额度账中当前使用账号的那一条）；未经中继 · 额度账中没有 ⇒ `null`（只显示名字）。
 */
usage: Usage | null, 
/**
 * 该条目最后一次读到距今超过 30 分钟。
 */
stale: boolean, 
/**
 * 悬停卡的行：每项一段文字与语气（额度账部分按它写好的项显示，出口按语气着色）。
 */
hover: Array<Array<QuotaCell>>, 
/**
 * 采样时间的说明（「采样于 12:03」，账号名的悬停提示，不单独成行）：出口在后面接上查询的是哪台机器（机器的显示名由出口负责）；没有 ⇒ `null`。
 */
sampled: string | null, 
/**
 * 该账号与所在机器的默认账号都已确定，且两者不同。
 */
differs: boolean, badge: { 
/**
 * 显示为「上次的」（幽灵头像）：不是当前运行中的账号。
 */
ghost: boolean, 
/**
 * 悬停提示。
 */
title: string, } | null, 
/**
 * 上游是自定义的（用户自己的网关）⇒ 写好的说明（额度不可见 · 不适用账号切换）：此时不显示用量、不显示徽章，面板据此显示一条提示。不是 ⇒ 不出现在线上。
 */
ownUpstream?: string, };
type SessionAccountReq = { sids: Array<string>, };
type SessionAccounts = { accounts: Array<SessionAccountOf>, };
```

用到的共用类型（见文末「共用类型」）：`QuotaCell` · `Tone` · `Usage` · `Words`

错误码：`bad_args`

#### `rotation-try`

试跑一份策略。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --rotation-try` · 写入语义：只读（幂等，可安全重试）

请求参数 `RotationTryReq` · 响应 `RotationTryReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type RotationTryReply = { now: number, 
/**
 * 该策略的说明（原文开头的 `//` 注释，各行以 `\n` 连接、空行分段）。
 */
description: string, 
/**
 * 给出 `settings` ⇒ 换上这份设置后的完整原文（文件头重写、代码不变），即存成文件的内容；未给出 ⇒ 缺省。
 */
source?: string, 
/**
 * 试运行「现在用」遇到不可用：恢复时间（无法确定 ⇒ `null`）；此时 `decision` 是不切换的判定。
 */
useNowRefused?: number | null, decision: RotTryDecision, timeline: RotTryTimeline, 
/**
 * 带了 `pool` ⇒ 整个池判定结果中每个账号一行（同 `rotation-view {pool}` 的形态）；未带 ⇒ 缺省。
 */
pool?: Array<RotPoolRow>, };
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
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `RotMate` · `RotPlate` · `RotPoolRow` · `RotTryDecision` · `RotTryLane` · `RotTryRow` · `RotTrySeg` · `RotTrySwitch` · `RotTryTick` · `RotTryTimeline` · `RotTryUse` · `Words`

错误码：`bad_args` · `bad_strategy`

#### `rotation-strategies`

策略目录。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --rotation-strategies` · 写入语义：只读（幂等，可安全重试）

请求参数 `RotationStrategiesReq` · 响应 `RotationStrategiesReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type RotationStrategiesReply = { 
/**
 * 按 id 排序。
 */
strategies: Array<RotStrategyItem>, 
/**
 * 本机当前加载的策略（「本机用」；空 ⇒ 本机不轮换）。
 */
plan: string, 
/**
 * `strategies/v3/` 中未加载的第三版脚本份数。
 */
oldScripts: number, };
type RotationStrategiesReq = Record<symbol, never>;
```

用到的共用类型（见文末「共用类型」）：`RotRemove` · `RotStrategyError` · `RotStrategyItem`

错误码：`bad_args`

#### `rotation-view`

一个会话 · 一份策略 · 本机某类 agent 账号池当前的轮换状态。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 接受 `view`（整个响应为 `rotation_view`） · CLI：`ccm -- --rotation-view` · 写入语义：只读（幂等，可安全重试）

请求参数 `RotationViewReq` · 响应 `RotationViewReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type RotAccount = { plate: RotPlate, meters: Array<RotMeter>, 
/**
 * 路由的第 2 段。
 */
account: string, kind: QuotaKind, 
/**
 * 该账号拥有的每个窗口（只依据它自己回看期内的读数，不依据 agent 类型的声明、不补项；回看期内出现过、当前读数中未在计时的窗口记为未开启），按窗口长度从短到长；回看期内没有任何读数（无法确定）⇒ 空。
 */
windows: Array<WinFact>, login: LoginState, 
/**
 * 实际不可用 ⇒ 有值；可用 ⇒ 缺省。
 */
blocked?: FactBlocked, };
type RotBoard = { all: Array<RotCell>, rows: Array<RotRow>, };
type RotCan = { reorder: boolean, off: boolean, };
type RotCell = { key: string, kind: RotFormKind, 
/**
 * 该 24 小时条字段对应的窗口（`5h` · `7d`）。
 */
window?: string, 
/**
 * 标签（24 小时条字段带窗口名）。
 */
label: Words, help?: string, 
/**
 * 当前生效的值（`null` ＝ 可空字段选了空选项；24 小时条 ⇒ `null`，分段在 `segs` 中）。
 */
v: unknown, 
/**
 * 数值输入框中显示的数（值为空选项时 ⇒ 声明默认值 · 下限 · 0 中第一个为数值的）。
 */
num?: number, from: RotFrom, 
/**
 * 可为空（`null`）：空选项的显示名。
 */
nullable?: string, choices?: Array<RotChoice>, min?: number, max?: number, segs?: Array<RotDaySeg>, 
/**
 * 数值字段前面的半句说明。
 */
lead?: string, 
/**
 * 该字段仅在另一个字段取某值时显示：挂在那个字段下面（那个字段的 `key`）。
 */
under?: string, 
/**
 * 分段中后面的窗口：可设为「与第一个窗口相同」，该按钮的文字（「同 5h」）。
 */
same?: string, 
/**
 * 该字段可［恢复默认］（自行设置的；分段中后面窗口单独设置的不算，它们通过［同第一窗］恢复）：两端据此显示该按钮。
 */
reset?: boolean, };
type RotChoice = { v: string, label: string, };
type RotDaySeg = { from: number, to: number, fromText: Words, toText: Words, v: number, text: Words, tip: Words, };
type RotFormKind = "percent" | "minutes" | "toggle" | "choice" | "daySegments";
type RotFrom = "own" | "all" | "default" | "same";
type RotGroup = "use" | "next" | "out" | "off";
type RotHint = { "k": "hold", account?: string, } | { "k": "strategyError", error: RotStrategyError, } | { "k": "tzUnknown", zone: string, } | { "k": "oldScripts", n: number, files: Array<RotOldFile>, } | { "k": "newer" } | { "k": "older", n: number, } | { "k": "wordsBad" } | { "k": "bookUnreadable", text: string, };
type RotHintAct = { does: RotHintDo, 
/**
 * 按钮上的文字。
 */
label: string, 
/**
 * 悬停提示；没有 ⇒ 缺省。
 */
tip?: string, };
type RotHintDo = { "k": "code", path: string, } | { "k": "rewrite" };
type RotJoinChoice = { value: RotJoin | null, label: string, shown: string, enabled: boolean, why?: string, head?: string, };
type RotJoinRow = { value: RotJoin | null, choices: Array<RotJoinChoice>, };
type RotLine = { account: string, group: RotGroup, state: string, why?: string, movable: boolean, stay?: string, };
type RotLogCause = { "k": "order" } | { "k": "unusable" } | { "k": "temp" } | { "k": "useNow" } | { "k": "hold", until?: number, } | { "k": "error" };
type RotLogPage = { 
/**
 * 记录总条数（不止本页）。
 */
total: number, 
/**
 * `true` ⇒ `total` 是准确值；`false` ⇒ 记录已达到保留上限，更早的可能已丢弃，`total` 是下界。
 */
exact: boolean, 
/**
 * 请求更早一页时传入的 `limit`；已到最早一条 ⇒ `null`。
 */
next: number | null, };
type RotLogRow = { because: string, 
/**
 * 「从哪个账号 → 到哪个账号」部分（按账号名写好，界面原样显示）。
 */
moved: string, at: number, from: string, to: string, cause: RotLogCause, 
/**
 * 原因：分配账号的积木给出的原因码 ＋ 原始数值（一行 JSON，读取时由帧面按文案表写成一句）；暂停发送的说明是写好的文字。
 */
why?: string, 
/**
 * 本次判定所依据的事实摘要（事后核查每次切换的原因）；未记录 ⇒ 缺省。
 */
saw?: RotSaw, };
type RotMark = { glyph?: string, dashed: boolean, tip: string, };
type RotMeter = { key: string, label: Words, used: number, full: boolean, };
type RotNote = { hint: RotHint, tone: Tone, text: string, 
/**
 * 复制用的详情（出错的那条带原始信息；其他没有）。
 */
detail?: string, 
/**
 * 该条的按钮，由后端一次给全（文字 · 悬停提示都已写好，界面原样显示、按 `does` 接线）：出错的那条 ⇒ 文件在策略目录中时有［查看代码］，
 * 使用旧版 ctx 写法时另有［照编辑器重写］。没有 ⇒ 线上不出现该字段。
 */
acts?: Array<RotHintAct>, };
type RotOldFile = { name: string, path: string, };
type RotRow = { account: string, 
/**
 * 该行在 `settings.accounts` 中的下标：修改设置 · 移出 · 拖动一律传入它（不以显示顺序作行号）。
 */
row: number, line: string, hover: string, cells: Array<RotCell>, rules: Array<string>, marks: Array<RotMark>, 
/**
 * 本机账号库中没有该账号（仍保留在账号列表中）：账号列表区块据此显示「清除库中没有的账号」。
 */
missing?: boolean, };
type RotSaw = { accounts: Array<RotSawAcct>, 
/**
 * 本会话用量速率：折合输入 token / 分钟。
 */
pace?: number, 
/**
 * 本会话用量速率的波动（σ/μ）。
 */
spread?: number, 
/**
 * 本会话上下文（token）。
 */
context?: number, };
type RotSawAcct = { id: string, windows: Array<RotSawWin>, };
type RotSawWin = { away?: number, key: string, span: number, open: boolean, used: number, resets?: number, rate?: number, 
/**
 * 该窗口「1% ≈ 多少用量」（折合输入 token；同额度账中的对应字段）：无法测算 ⇒ 缺省。
 */
tokensPerPct?: number, };
type RotSeat = { account?: string, why?: string, mates: Array<RotMate>, 
/**
 * 暂停发送（池中每个账号都无法发送）⇒ 「停到 14:05」的说明（由后端写；无法确定时间 ⇒ 缺省）；已分配到账号 ⇒ 缺省。
 */
hold?: string, };
type RotTarget = { sid: string, } | { strategy: string, } | { pool: AgentKind | null, };
type RotationViewReply = { now: number, 
/**
 * `now` 的时钟时间（`HH:MM`，按查看方机器的时区）。
 */
nowText: string, 
/**
 * 会话形态：该会话的名称（同历史清单中的对应字段：重命名 ＞ 标题 ＞ 第一句；本机记录树中找不到 ⇒ 会话 ID 前 8 位）；
 * 池形态：「{家} · N 条会话」；设置页查看一份策略 ⇒ `null`。
 */
title: string | null, 
/**
 * 所用的策略；会话不轮换（未选策略）⇒ `null`，此时 `decision` 也为 `null`、只使用启动会话的账号。
 */
strategy: RotStrategyItem | null, 
/**
 * 各设置字段按声明解析好（当前值 · 来源 · 文字）：会话 ⇒ 取自它的副本；设置页 ⇒ 取自文件当前内容。
 */
board: RotBoard, 
/**
 * 启动会话所用的账号 · 当前使用的账号。
 */
start: string, current: string, 
/**
 * 会话形态的顺序（设置页 ⇒ 空）：第一项 ＝ 使用中的账号，往下是接下来的使用顺序（拖动排出的 · 策略给出的），当前不可用的与暂不使用的排在最后。
 */
lineup: Array<RotLine>, 
/**
 * 会话形态：该会话有拖动排出的顺序（「照策略排」会清除它）。
 */
manual: boolean, 
/**
 * 该会话暂不使用的账号。
 */
off: Array<string>, 
/**
 * 每个账号的事实 ＋ 账号标识，按账号列表的顺序（列表中没有的接在后面）。
 */
accounts: Array<RotAccount>, 
/**
 * 账号列表中有几个账号（`accounts` 的前这么多项来自列表）。
 */
listed: number, decision: RotTryDecision | null, 
/**
 * 推演（只有设置页形态才有：修改一个字段即可看到之后如何切换；会话形态 · 不轮换 ⇒ 缺省）。
 */
timeline?: RotTryTimeline, 
/**
 * 账号切换记录（只有会话才有）。
 */
log: Array<RotLogRow>, 
/**
 * 请求带了 `limit` ⇒ `log` 是最近的几条，该字段给出总条数及如何继续加载更早的记录；未带 ⇒ 缺省（`log` 为完整记录）。
 */
logPage?: RotLogPage, hints: Array<RotNote>, 
/**
 * 会话形态当前可执行的操作（设置页 ⇒ 缺省）。
 */
can?: RotCan, 
/**
 * 编辑小窗底行的完整说明：所编辑的策略 ＋（有会话仍在使用旧版 ⇒ 对应提示的说明；没有会话在使用 ⇒ 说明没有）。不轮换 ⇒ 缺省。
 */
foot?: string, 
/**
 * 会话形态：分配到的账号 · 原因 · 同池各会话所在账号（不轮换 · 不在池中 ⇒ 缺省）。
 */
seat?: RotSeat, 
/**
 * 会话形态：「轮换」字段（不轮换 · 本机池 · 独立一份）；其他形态 ⇒ 缺省。
 */
join?: RotJoinRow, 
/**
 * 池形态：每个账号一行（其他形态 ⇒ 缺省）。
 */
pool?: Array<RotPoolRow>, };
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

用到的共用类型（见文末「共用类型」）：`AgentKind` · `FactBlocked` · `FactWhy` · `LoginState` · `QuotaKind` · `RotJoin` · `RotMate` · `RotPlate` · `RotPoolRow` · `RotRemove` · `RotStrategyError` · `RotStrategyItem` · `RotTryDecision` · `RotTryLane` · `RotTryRow` · `RotTrySeg` · `RotTrySwitch` · `RotTryTick` · `RotTryTimeline` · `RotTryUse` · `Tone` · `WinFact` · `Words`

错误码：`bad_args` · `no_session` · `no_strategy`

#### `rotation-settings`

改一份策略的设置。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --rotation-settings` · 写入语义：条件写入（请求参数 `ifRev` 携带从所属机器读到的版本标识，不一致时返回 `stale` 等错误码）

请求参数 `RotationSettingsReq` · 响应 `RotStrategyRev`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type RotBadCell = { cell: string, code: string, };
type RotEdit = { "set": { key: string, row?: number, v: unknown, } } | { "reset": { key: string, row?: number, } } | { "seg": { key: string, row?: number, window: string, at?: number, seg?: RotSeg, } } | { "same": { key: string, row?: number, window: string, same: boolean, } } | { "move": { from: number, to: number, } } | { "add": { account: string, } } | { "remove": { row: number, } } | { "prune": Record<symbol, never> };
type RotRefused = { cells: Array<RotBadCell>, };
type RotSeg = { from: string, to: string, v: number, };
type RotationSettingsReq = { strategy: string, edit: RotEdit, ifRev: string, };
```

用到的共用类型（见文末「共用类型」）：`RotStale` · `RotStrategyRev`

错误码：`bad_args` · `no_strategy` · `refused` · `stale` · `io_failed`

失败时带 `data` 的错误码：`refused` ⇒ `RotRefused` · `stale` ⇒ `RotStale`

#### `rotation-plan`

本机使用的策略。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --rotation-plan` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `RotationPlanReq` · 响应 `RotDone`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type RotationPlanReq = { strategy: string | null, };
```

用到的共用类型（见文末「共用类型」）：`RotDone`

错误码：`bad_args` · `no_strategy` · `io_failed`

#### `rotation-join`

会话进哪个池子。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --rotation-join` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `RotationJoinReq` · 响应 `RotDone`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type RotationJoinReq = { sid: string, pool: RotJoin | null, };
```

用到的共用类型（见文末「共用类型」）：`RotDone` · `RotJoin`

错误码：`bad_args` · `no_session` · `no_strategy` · `io_failed`

#### `rotation-temp`

会话侧的临时动作。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --rotation-temp` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `RotationTempReq` · 响应 `RotationTempReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type RotTempOp = { "move": { account: string, to: number, } } | "clear" | { "off": { account: string, off: boolean, } };
type RotationTempReply = { temp: Array<string>, off: Array<string>, };
type RotationTempReq = { sid: string, op: RotTempOp, };
```

错误码：`bad_args` · `no_session` · `not_listed` · `unusable` · `io_failed`

#### `rotation-use-now`

立即使用该账号。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --rotation-use-now` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `RotationUseNowReq` · 响应 `RotDone`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type RotationUseNowReq = { sid: string, account: string, };
```

用到的共用类型（见文末「共用类型」）：`RotDone`

错误码：`bad_args` · `no_session` · `not_listed` · `unusable` · `io_failed`

#### `rotation-strategy-add`

加一份策略。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --rotation-strategy-add` · 写入语义：动作（不自动重试）

请求参数 `RotationStrategyAddReq` · 响应 `RotStrategyId`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type RotBadStrategy = { line?: number, };
type RotationStrategyAddReq = { 
/**
 * 一份策略文件的原文（说明 ＋ 文件头 ＋ 代码）：从文件添加；缺省 ⇒ 新建（按编辑器当前版本，账号列表 ＝ 账号库的全部账号，时区 ＝ 本机时区）。
 */
source?: string, 
/**
 * 保存的文件名（＝ 标题）。
 */
name: string, };
```

用到的共用类型（见文末「共用类型」）：`RotStrategyId`

错误码：`bad_args` · `bad_strategy` · `io_failed`

失败时带 `data` 的错误码：`bad_strategy` ⇒ `RotBadStrategy`

#### `rotation-strategy-copy`

复制一份策略。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --rotation-strategy-copy` · 写入语义：动作（不自动重试）

请求参数 `RotationStrategyCopyReq` · 响应 `RotStrategyId`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type RotationStrategyCopyReq = { id: string, name: string, };
```

用到的共用类型（见文末「共用类型」）：`RotStrategyId`

错误码：`bad_args` · `no_strategy` · `io_failed`

#### `rotation-strategy-rename`

重命名策略。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --rotation-strategy-rename` · 写入语义：条件写入（请求参数 `ifRev` 携带从所属机器读到的版本标识，不一致时返回 `stale` 等错误码）

请求参数 `RotationStrategyRenameReq` · 响应 `RotStrategyId`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type RotationStrategyRenameReq = { id: string, name: string, ifRev: string, };
```

用到的共用类型（见文末「共用类型」）：`RotStale` · `RotStrategyId`

错误码：`bad_args` · `no_strategy` · `stale` · `io_failed`

失败时带 `data` 的错误码：`stale` ⇒ `RotStale`

#### `rotation-strategy-delete`

删一份策略。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --rotation-strategy-delete` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `RotationStrategyDeleteReq` · 响应 `RotDone`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type RotInUse = { sids: Array<string>, };
type RotationStrategyDeleteReq = { id: string, };
```

用到的共用类型（见文末「共用类型」）：`RotDone`

错误码：`bad_args` · `no_strategy` · `in_use` · `io_failed`

失败时带 `data` 的错误码：`in_use` ⇒ `RotInUse`

#### `rotation-strategy-tz`

给策略设时区。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --rotation-strategy-tz` · 写入语义：条件写入（请求参数 `ifRev` 携带从所属机器读到的版本标识，不一致时返回 `stale` 等错误码）

请求参数 `RotationStrategyTzReq` · 响应 `RotStrategyRev`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type RotationStrategyTzReq = { id: string, tz: string, ifRev: string, };
```

用到的共用类型（见文末「共用类型」）：`RotStale` · `RotStrategyRev`

错误码：`bad_args` · `no_strategy` · `stale` · `io_failed`

失败时带 `data` 的错误码：`stale` ⇒ `RotStale`

#### `rotation-strategy-rewrite`

照编辑器重写一份策略。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --rotation-strategy-rewrite` · 写入语义：条件写入（请求参数 `ifRev` 携带从所属机器读到的版本标识，不一致时返回 `stale` 等错误码）

请求参数 `RotationStrategyRewriteReq` · 响应 `RotStrategyRev`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type RotationStrategyRewriteReq = { id: string, ifRev: string, };
```

用到的共用类型（见文末「共用类型」）：`RotStale` · `RotStrategyRev`

错误码：`bad_args` · `no_strategy` · `stale` · `unfit` · `io_failed`

失败时带 `data` 的错误码：`stale` ⇒ `RotStale`

#### `apikey-key-set`

为一个账号写入 key，写入后读回。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --apikey-key-set` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `KeySetReq` · 响应 `null`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type KeySetReq = { 
/**
 * 这个号的账号目录。
 */
configDir: string, 
/**
 * 明文。缺 / 空 ＝ 不碰那一格（只改端点 · 鉴权式 · 模型映射时已有 key 原样留着）；那一行写完没有 key 又不是 `none` ⇒ 拒。
 */
key?: string, 
/**
 * 这个账号的第三方端点：缺 / `null` / 空串 ＝ 不碰那一格（只配 key 时已有端点原样留着）。
 */
baseUrl?: string | null, 
/**
 * 鉴权式（`cmd_wire::accounts::AuthStyle`）：缺 ＝ 不碰那一格；`none` ⇒ 不收 key、摘掉那一行的 key。
 */
authStyle?: AuthStyle, 
/**
 * 模型名映射：给了的档照写，空串摘掉那一档，没给的不动。
 */
models?: KeyModels, };
```

用到的共用类型（见文末「共用类型」）：`AuthStyle` · `KeyModels`

错误码：`bad_args` · `bad_file` · `io_failed`

#### `accounts-list`

账号清单。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 仅在流上可用 · 写入语义：只读（幂等，可安全重试）

请求参数 `AccountsListReq` · 响应 `AccountsList`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type AccountRow = { 
/**
 * `configDir` 的显示形式（本机按自己的家目录写好的 `~/…`，界面原样显示）；账号 0 ⇒ `null`。
 */
configDirShown: string | null, 
/**
 * API 账号在本机 apikey 表中对应行的掩码（只保留末四位）；订阅账号 / 表中没有 / 未配置 key ⇒ `null`。key 本身从不离开后端。
 */
keyMasked: string | null, 
/**
 * 同上，该行端点的主机（含端口），由后端写好、只此一处（账号行第二行中的主机也取自这里）；未配置端点 ⇒ `null`。
 */
endpointHost: Words | null, 
/**
 * key 表中该行的鉴权方式（[`AuthStyle`]，同 `accounts-add` 的对应字段）；表中没有该账号的行 ⇒ 缺省。
 */
authStyle?: AuthStyle, 
/**
 * key 表中该行的模型名映射；没有该行 · 一档都没写 ⇒ 缺省。
 */
models?: KeyModels, 
/**
 * 该账号的 agent 类型支持哪几档模型名映射（`main` · `small` · `subagent` 的子集，取自适配层的对应字段）：创建 · 编辑账号的对应字段据此绘制；没有 ⇒ 空。
 */
modelSlots?: Array<string>, 
/**
 * 账号菜单中每一项右侧的徽章。
 */
badge: Badge, 
/**
 * 账号标识上的一两个字（绘制在账号颜色块中，唯一写法在后端）。
 */
plate: Words, 
/**
 * 账号行第二行的说明：类型字（同额度卡首行的对应项）· 该账号的信息项（邮箱 · 需登录 · 端点的主机），由后端写好，两端原样显示。
 */
kindLine: Words, 
/**
 * 该账号的紧凑额度项（恢复菜单 · 新会话对话框 · 手机机器页中每个账号后面的一项；取自同一份 `quota-read` 结果，由后端 `with_quota` 写入，两端原样显示）：
 * 订阅账号 ⇒ 第一个语义位对应的项，`text` 是该项的全部文字（位名 · 值 · 重置时间），`tone` 是该项的语气（数据过旧也显示为 warn）；
 * 按量计费账号 ⇒ 一项（`按量` · 被拒说明，`slot` 为空串）；额度账无法读取 ⇒ 一项 `5h 读不到`；从未出过数据的订阅账号 · 额度账中没有 ⇒ 空。最多一项。
 */
slots: Array<SlotShow>, 
/**
 * 该账号在额度账中的各行（设置页原样显示：收到几个窗口就列几行）：同一份 `quota-read` 结果中该账号的 `rows`，由后端 `with_quota` 原样复制，
 * 只去掉标题中账号行已有的几项（名字 · 类型 · 登录状态），保留被拒截止时间 · 无采样（没有则不成行）；
 * 额度账无法读取 ⇒ 一行 `5h 读不到`；额度账中没有该账号 ⇒ 空。
 */
quota?: Array<Array<QuotaCell>>, 
/**
 * 不可选（`selectable: false`）的原因：需登录 · 未配置 key · 未隔离 · 账号目录不存在；可选 ⇒ `null`。
 * 账号 0 不经过账号选择（启动它走「不指定账号」的路径）⇒ 恒为 `null`。
 */
unselectable: Words | null, 
/**
 * 该账号所属 agent 类型的 MCP 登录不在账号之间同步（`mcp_logins_exec::logins_shared` 判定为 `None`）⇒ 给出说明，两端在第一行原样显示；同步 ⇒ 缺省。
 */
mcpLogins?: Words, 
/**
 * 是否提供［登录…］：需登录、且该 agent 类型支持在 app 内登录 ⇒ `true`（需登录却无法登录的，原因见 `unselectable`）。
 */
login: boolean, 
/**
 * 是否提供［退出登录］：该 agent 类型声明了退出登录命令、且该账号是已登录的订阅账号 ⇒ `true`（`login-out`）；缺省 ＝ 不提供。
 */
signOut?: boolean, 
/**
 * 是否提供［登录状态］：该 agent 类型声明了登录状态命令、且该账号是订阅账号 ⇒ `true`（`login-status`）；缺省 ＝ 不提供。
 */
status?: boolean, 
/**
 * 是否列入新建会话的账号选择列表：已隔离且有配置目录 ⇒ `true`（需登录的照样列出、显示为灰色，能否选择看 `selectable`）；
 * 账号 0（不经过账号选择）· 原地模式 ⇒ `false`。两个出口据此列出，不自行判定。
 */
newSession: boolean, 
/**
 * 本机配置文件中映射到该账号的命令名（按配置文件中的顺序；由帧面宿主读取配置文件填入，账号库不读取配置文件）；没有 ⇒ 缺省。
 */
commands?: Array<string>, 
/**
 * 删除该账号的确认对话框中的正文与「删除 · 保留」两行（由 `library::remove_ask` 写好，两端原样显示）；旧版后端 ⇒ 缺省。
 */
removeAsk?: RemoveAsk, name: string, 
/**
 * 账号的显示名（账号 0 ⇒ 「~/.claude」，其余为原名）。
 */
label: string, email: string, 
/**
 * `null` ＝ 账号 0（下游据此不注入配置目录字段）。
 */
configDir: string | null, isDefault: boolean, 
/**
 * `isolated` · `in-place`。
 */
mode: string, exists: boolean, 
/**
 * 凭据文件是否存在（不代表凭据有效；可用性看 `authReady`）。
 */
loggedIn: boolean, 
/**
 * `subscription` · `api-key`。
 */
authKind: string, authReady: boolean, 
/**
 * 可用于启动会话 / 设为默认（`acct_core::account_selectable`）。
 */
selectable: boolean, 
/**
 * 账号颜色（`--acct-c0..c7` 中的第几个，属于账号库中的事实），界面只负责绘制；库中未给出 ⇒ 缺省（绘制为中性色）。
 */
color?: number, 
/**
 * 该账号所属的 agent 类型（线上的 kind；清单中未写的按默认 agent 类型给出）；无法识别 ⇒ 缺省。
 */
agent?: AgentKind, 
/**
 * 账号表中写了、注册表中无法识别的 agent 类型（原样）：此时 `agent` 缺省。能识别 · 未写 ⇒ 缺省（未写的按默认 agent 类型填入 `agent`）。
 */
unknownAgent?: string, };
type AccountsFace = "ready" | "notEnabled";
type AccountsList = { meta: ListMeta, 
/**
 * 每个账号一行，按清单顺序。
 */
accounts: Array<AccountRow>, 
/**
 * 「可用但有缺失」的说明（多项同时存在 ⇒ 连成一句）：已启用却没有账号 0（写清单的一方版本过旧，不支持账号 0）·
 * 本机的 API key 凭据文件权限不是仅本人可读（哪里过宽 ＋ 如何修复；无法检查 ⇒ 原因）；都没有 ⇒ `null`。
 */
notice: string | null, };
type AccountsListReq = { 
/**
 * 本次启动会话的 agent 类型（线上的 kind，同 `session-open-facts` 给出的对应字段；空串 ⇒ 默认 agent 类型，注册表中没有 ⇒ `bad_args`）。
 */
agent: AgentKind, };
type Badge = { text: Words, warn: boolean, };
type ListMeta = { 
/**
 * 本机已创建账号库（清单可读取）。
 */
enabled: boolean, manifestPath: string, updatedAt: string | null, 
/**
 * 清单中能识别的账号数。
 */
count: number, 
/**
 * 本机账号库状态不明时的说明：清单存在却无法读取 · 不是 JSON · 版本不支持 · 无法确定家目录，各有一句；
 * 没有清单（未启用多账号，属正常状态）⇒ `null`。两端有就原样显示，需手动处理的清单也按它说明。
 */
error: string | null, 
/**
 * 本机不支持多账号的原因（支持 ⇒ `null`）。
 */
unsupported: string | null, 
/**
 * 删除默认账号之后新会话的默认账号（与删除账号命令给出的结果相同）。
 */
nextDefault: string | null, 
/**
 * 本机的默认账号（第一个被标记的账号，没有标记 ⇒ 第一个账号；`acct_core::effective_default`）。
 */
effectiveDefault: string | null, 
/**
 * 新账号支持哪几档模型名映射（创建时未指定 agent 类型 ⇒ 默认 agent 类型，档位同 [`AccountRow`] 的 `modelSlots`）：创建账号表单据此绘制；没有 ⇒ 空。
 */
newSlots?: Array<string>, 
/**
 * 账号区块的形态：已创建账号库且至少有一个账号 ⇒ `ready`；其他情况（未创建 · 没有账号 · 本机不支持多账号）⇒ `notEnabled`。
 * 两端据此显示账号区块（需更新 · 未查询到这两种是本次查询未成功，不在该字段中）。
 */
face: AccountsFace, 
/**
 * 是否启用账号颜色：可选账号（`selectable`）至少两个 ⇒ true（只有一个账号时颜色起不到区分作用）。两端据此显示，不自行计数。
 */
colorsActive: boolean, 
/**
 * 机器列表中该行右侧的说明（不支持多账号 · 未启用 · `账号 N · 默认 X`），由后端写好，两端原样显示。
 */
summary: string, };
type RemoveAsk = { 
/**
 * 删除的是默认账号且有接替者 ⇒ 「之后新会话默认 X」；其他情况 ⇒ 缺省。
 */
body?: string, 
/**
 * 「删除」行 · 「保留」行。
 */
rows: Array<InterruptRow>, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `AuthStyle` · `InterruptRow` · `KeyModels` · `QuotaCell` · `SlotShow` · `Tone` · `Words`

错误码：`bad_args` · `too_large`

#### `machine-interrupts`

停 / 重启 / 更新 / 卸载一台的 cc-monitor 之前，会打断什么。

接受 `args` · 可取消 · CLI：`ccm -- --machine-interrupts` · 写入语义：只读（幂等，可安全重试）

请求参数 `MachineInterruptsReq` · 响应 `MachineInterruptsReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type FilewinBusy = { unsaved: number, running: number, };
type InterruptAct = "stop" | "restart" | "update" | "uninstall";
type MachineInterruptsReply = { relayedSessions: number | null, relayedMaybe: number, liveStreams: number, forwards: number, rows: Array<InterruptRow>, confirm?: Words, };
type MachineInterruptsReq = { 
/**
 * 要停止的机器：其他机器 ⇒ 本机后端经该机器的常驻流查询其自身数据（会话的三个字段），再统计本机记录中通往它的转发；缺失 · 本机 ⇒ 只返回本机的数据。
 */
machine?: string | null, 
/**
 * `true` ⇒ 查询的是「重启 / 退出 cc-monitor」：本机后端设置为随其退出一起停止时才统计会话与记录中的全部转发，否则全部为零。
 */
appExit?: boolean | null, 
/**
 * 带 `appExit` 时 `true` ⇒ 按本机的机器表一并查询各机器（各机器按自己的退出行为响应，将响应结果累加；无法查询的不计入）。
 * 向这些机器查询时不携带此字段（不继续向下扩散）。
 */
fleet?: boolean | null, 
/**
 * 停止时长：停止 · 卸载会持续到再次启动，重启 · 更新只停止几秒（决定「中断」行的标题与实时项）；缺失 ⇒ 停止。
 */
act?: InterruptAct | null, 
/**
 * 请求方各文件窗口的两项计数（桌面端实时读取其表）；带 `appExit` 却缺失 ⇒ 文件窗口一项显示无法统计。
 */
files?: FilewinBusy | null, };
```

用到的共用类型（见文末「共用类型」）：`InterruptRow` · `Words`

错误码：`bad_args`

#### `accounts-init`

新建账号库。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --accounts-init` · 写入语义：动作（不自动重试）

请求参数 `AccountInitArgs` · 响应 `AccountChange`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type AccountInitArgs = { name: string, 
/**
 * true ⇒ 只预演不执行（返回将要执行的各步骤）。
 */
dryRun?: boolean, };
```

用到的共用类型（见文末「共用类型」）：`AccountChange` · `AccountRef` · `AliasChange`

错误码：`bad_args` · `io_failed` · `not_enabled` · `refused` · `unsupported`

#### `accounts-add`

新建一个账号。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --accounts-add` · 写入语义：动作（不自动重试）

请求参数 `AccountAddArgs` · 响应 `AccountChange`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type AccountAddArgs = { name: string, kind: AccountKind, 
/**
 * 订阅账号：导入哪一份凭据文件（位于家目录下；也接受 `~/` 开头）。缺省 ⇒ 创建后另行登录（`login-start`）。
 */
credFile?: string, 
/**
 * API 账号：上游地址（缺省 / 空 = 该 agent 的默认上游）。
 */
baseUrl?: string, 
/**
 * API 账号：key 明文。只在请求方向出现一次。
 */
key?: string, 
/**
 * true ⇒ 创建后设为默认账号（`ccm` 不带 `--account` 时使用）。
 */
isDefault?: boolean, dryRun?: boolean, 
/**
 * 该账号所属的 agent 类型（线上的 kind）；缺省 ⇒ 默认 agent 类型，注册表中没有 ⇒ `refused`。
 */
agent?: AgentKind, 
/**
 * API 账号：鉴权方式（[`AuthStyle`]）。缺省 ⇒ 不写该字段（`bearer`）；`none` ⇒ 不接受 key，不发送任何鉴权头。
 */
authStyle?: AuthStyle, 
/**
 * API 账号：模型名映射（按该 agent 类型支持的档位，`modelSlots`）。
 */
models?: KeyModels, };
type AccountKind = "subscription" | "api-key";
```

用到的共用类型（见文末「共用类型」）：`AccountChange` · `AccountRef` · `AgentKind` · `AliasChange` · `AuthStyle` · `KeyModels`

错误码：`bad_args` · `io_failed` · `not_enabled` · `refused` · `unsupported`

#### `accounts-remove`

删除一个账号。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --accounts-remove` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `AccountRemoveArgs` · 响应 `AccountChange`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type AccountRemoveArgs = { name: string, 
/**
 * 删除默认账号时必须为 true。
 */
force?: boolean, dryRun?: boolean, };
```

用到的共用类型（见文末「共用类型」）：`AccountChange` · `AccountRef` · `AliasChange`

错误码：`bad_args` · `io_failed` · `not_enabled` · `refused` · `unsupported`

#### `accounts-set-default`

设置默认账号。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --accounts-set-default` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `AccountNameArgs` · 响应 `AccountChange`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

用到的共用类型（见文末「共用类型」）：`AccountChange` · `AccountNameArgs` · `AccountRef` · `AliasChange`

错误码：`bad_args` · `io_failed` · `not_enabled` · `refused` · `unsupported`

#### `accounts-repair`

修复账号库（幂等）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --accounts-repair` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `AccountRepairArgs` · 响应 `AccountChange`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type AccountRepairArgs = { dryRun?: boolean, };
```

用到的共用类型（见文末「共用类型」）：`AccountChange` · `AccountRef` · `AliasChange`

错误码：`bad_args` · `io_failed` · `not_enabled` · `refused` · `unsupported`

#### `accounts-rollback`

按一份备份还原。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --accounts-rollback` · 写入语义：条件写入（请求参数 `backup` 携带从所属机器读到的版本标识，不一致时返回 `stale` 等错误码）

请求参数 `AccountRollbackArgs` · 响应 `AccountChange`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type AccountRollbackArgs = { backup: string, dryRun?: boolean, };
```

用到的共用类型（见文末「共用类型」）：`AccountChange` · `AccountRef` · `AliasChange`

错误码：`bad_args` · `io_failed` · `not_enabled` · `refused` · `unsupported`

#### `accounts-verify`

校验账号库。

不接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --accounts-verify` · 写入语义：只读（幂等，可安全重试）

请求参数 `NoArgs` · 响应 `VerifyReport`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type CheckLevel = "ok" | "warn" | "fail" | "skip";
type VerifyCheck = { level: CheckLevel, 
/**
 * 所涉及的账号；全局检查项 ⇒ `None`。
 */
account: string | null, text: string, };
type VerifyReport = { 
/**
 * 没有任何 `fail`。
 */
pass: boolean, fails: number, 
/**
 * 未通过的检查项（不含 `ok`）。
 */
checks: Array<VerifyCheck>, 
/**
 * 本次共检查了几项（含 `ok`）。
 */
total: number, 
/**
 * 有不一致 ⇒ 后端写好的说明（第一条不一致的说明，再接「另 ×N」）：账号页的检查栏原样显示，不计数、不筛选、不拼接。全部一致 ⇒ 不出现在线上。
 */
headline?: string, };
```

用到的共用类型（见文末「共用类型」）：`NoArgs`

错误码：`bad_args` · `io_failed` · `unsupported`

#### `accounts-login-cmd`

在终端中登录一个账号的命令行。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --accounts-login-cmd` · 写入语义：只读（幂等，可安全重试）

请求参数 `AccountNameArgs` · 响应 `AccountLoginCmd`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type AccountLoginCmd = { cmd: string, };
```

用到的共用类型（见文末「共用类型」）：`AccountNameArgs`

错误码：`bad_args` · `io_failed` · `refused` · `unsupported`

#### `accounts-mcp-read`

本机各账号共用的用户级 MCP 当前状态。

不接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --accounts-mcp-read` · 写入语义：只读（幂等，可安全重试）

请求参数 `NoArgs` · 响应 `AccountMcpView`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

用到的共用类型（见文末「共用类型」）：`AccountMcpChoice` · `AccountMcpConflict` · `AccountMcpServer` · `AccountMcpView` · `AgentKind` · `NoArgs`

错误码：`bad_args` · `io_failed` · `refused`

#### `accounts-mcp-remove`

从各账号共用的用户级 MCP 中删除一项。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --accounts-mcp-remove` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `AccountMcpNameArgs` · 响应 `AccountMcpView`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type AccountMcpNameArgs = { name: string, agent?: AgentKind, };
```

用到的共用类型（见文末「共用类型」）：`AccountMcpChoice` · `AccountMcpConflict` · `AccountMcpServer` · `AccountMcpView` · `AgentKind`

错误码：`bad_args` · `io_failed` · `not_found` · `refused`

#### `accounts-mcp-pick`

两边都修改过的条目使用哪个版本。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --accounts-mcp-pick` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `AccountMcpPickArgs` · 响应 `AccountMcpView`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type AccountMcpPickArgs = { name: string, from?: string, agent?: AgentKind, };
```

用到的共用类型（见文末「共用类型」）：`AccountMcpChoice` · `AccountMcpConflict` · `AccountMcpServer` · `AccountMcpView` · `AgentKind`

错误码：`bad_args` · `io_failed` · `not_found` · `refused`

#### `accounts-mcp-sync`

停止 / 开启各账号之间的用户级 MCP 同步（定义与登录共用一个开关）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --accounts-mcp-sync` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `AccountMcpSyncArgs` · 响应 `AccountMcpView`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type AccountMcpSyncArgs = { on: boolean, };
```

用到的共用类型（见文末「共用类型」）：`AccountMcpChoice` · `AccountMcpConflict` · `AccountMcpServer` · `AccountMcpView` · `AgentKind`

错误码：`bad_args` · `io_failed` · `refused`

#### `login-start`

在 app 中登录一个账号，或账号中的一个 MCP 服务器：启动该 agent 的登录子命令，返回登录链接（本连接断开时作业结束）。

接受 `args` · 在连接内直接完成 · 仅在流上可用 · 写入语义：动作（不自动重试）

请求参数 `LoginStartArgs` · 响应 `LoginStarted`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type LoginStartArgs = { 
/**
 * 打开登录链接的浏览器在后端这台上（桌面连本机）：登录页回跳到这台的本机端口，那一家自己登完。
 * 缺 ⇒ 按「不在」答（说「会自己登完」却登不完是假话，反过来只是多留一个粘的框）。
 */
browserHere?: boolean, } & ({ "kind": "account", agent?: AgentKind, account: string, } | { "kind": "mcp", agent: AgentKind, account: string | null, server: string, projectDir: string | null, });
type LoginStarted = { job: string, url: string, paste: PasteKind, 
/**
 * 显示码那一形印的那段码（人在登录页里填它）；别的形 ⇒ `null`。
 */
code: string | null, auto: boolean, 
/**
 * 那一家自己在这台开了登录页（它那一形自己开浏览器、发起它的浏览器又在这台）⇒ 界面不再开第二页。
 */
opened: boolean, 
/**
 * 这一趟只能在那一台的浏览器里登完（不粘回、发起它的浏览器又不在那一台）⇒ 写好的那一句（两端照摆）；别的 ⇒ `null`。
 */
elsewhere: string | null, };
type PasteKind = "code" | "redirectUrl" | "showCode" | "noPaste";
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `LoginAgain` · `LoginAgainHow`

错误码：`bad_args` · `not_found` · `unsupported` · `failed`

失败时带 `data` 的错误码：`not_found` ⇒ `LoginAgain` · `unsupported` ⇒ `LoginAgain` · `failed` ⇒ `LoginAgain`

#### `login-finish`

把粘贴回来的内容（登录页上的代码 · 浏览器回跳的地址）传给对应的登录作业，并等待该 agent 完成登录。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 仅在流上可用 · 写入语义：动作（不自动重试）

请求参数 `LoginFinishReq` · 响应 `LoginDone`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type LoginDone = { target: LoginStartReq, };
type LoginFinishReq = { job: string, 
/**
 * 登录页上给的那一段（原样；不进日志、不回显）。
 */
pasted: string, };
type LoginStartReq = { "kind": "account", agent?: AgentKind, account: string, } | { "kind": "mcp", agent: AgentKind, account: string | null, server: string, projectDir: string | null, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `LoginAgain` · `LoginAgainHow`

错误码：`bad_args` · `bad_paste` · `refused` · `no_job` · `child_timed_out`

失败时带 `data` 的错误码：`bad_paste` ⇒ `LoginAgain` · `refused` ⇒ `LoginAgain` · `no_job` ⇒ `LoginAgain` · `child_timed_out` ⇒ `LoginAgain`

#### `login-out`

退出一个账号的登录（运行该 agent 声明的退出命令）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --login-out` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `LoginAccountReq` · 响应 `LoginSignedOut`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type LoginSignedOut = { said: string, };
```

用到的共用类型（见文末「共用类型」）：`LoginAccountReq`

错误码：`bad_args` · `not_found` · `unsupported` · `failed`

#### `login-status`

查询一个账号是否已登录（运行该 agent 声明的状态命令）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --login-status` · 写入语义：只读（幂等，可安全重试）

请求参数 `LoginAccountReq` · 响应 `LoginStatusRead`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type LoginStatusRead = { said: string, };
```

用到的共用类型（见文末「共用类型」）：`LoginAccountReq`

错误码：`bad_args` · `not_found` · `unsupported` · `failed`

#### `login-cancel`

收一份登录作业。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 仅在流上可用 · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `LoginCancelReq` · 响应 `LoginCancelled`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/accounts/TypedCommands.ts`）：

```ts
type LoginCancelReq = { job: string, };
type LoginCancelled = { was: boolean, };
```

错误码：`bad_args`

## 共用类型

```ts
type AccountChange = { applied: boolean, 
/**
 * 已执行（或将要执行）的每一步，每步一行。
 */
steps: Array<string>, 
/**
 * 提示（不阻止本次操作）。
 */
notes: Array<string>, 
/**
 * 本次留下的备份（回滚时使用的名字）；无修改 ⇒ `None`。
 */
backup: string | null, 
/**
 * `accounts-add`：新建的账号。
 */
account: AccountRef | null, 
/**
 * `accounts-init` / `accounts-add`：该账号会自动获得的别名（预演时也给出）。
 */
aliasNames: Array<string>, 
/**
 * `accounts-add` 的 API 账号：key 写入 apikey 表后的掩码。
 */
keyMasked: string | null, 
/**
 * 账号已创建、key 却未写入时的说明（界面据此让用户在该行重新填写）。
 */
keyProblem: string | null, 
/**
 * 创建 / 删除账号时改动的别名文件，每份一条；其他命令 ⇒ 空。
 */
aliases: Array<AliasChange>, };
type AccountMcpChoice = { 
/**
 * 选择此版本时传回的 `from`（`None` = 共享的版本）。
 */
from: string | null, 
/**
 * 当前持有此版本的账号。
 */
holders: Array<string>, 
/**
 * 此版本表示「没有这一条」（已在 cc-monitor 中删除）。
 */
gone: boolean, };
type AccountMcpConflict = { name: string, 
/**
 * 所属的 agent 类型（线上的 kind）；缺省 ⇒ 默认 agent 类型（同 `mcp-read`）。
 */
agent?: AgentKind, 
/**
 * 该栏包含多种 agent 类型时，该 agent 类型的显示名（后端按注册表给出；只有一种 ⇒ 缺省，界面不显示 agent 类型）。
 */
agentSaid?: string, choices: Array<AccountMcpChoice>, };
type AccountMcpServer = { name: string, agent?: AgentKind, 
/**
 * 该栏包含多种 agent 类型时，该 agent 类型的显示名（后端按注册表给出；只有一种 ⇒ 缺省，界面不显示 agent 类型）。
 */
agentSaid?: string, };
type AccountMcpView = { 
/**
 * 本机是否有账号库（没有 ⇒ 不同步，以下字段均为空）。
 */
enabled: boolean, 
/**
 * 各账号之间是否在同步（用户已停止 ⇒ `false`：各账号各自管理，`conflicts` 恒为空）。
 */
sync: boolean, 
/**
 * 共享集合中的服务器：按 agent 类型顺序，同一 agent 类型内按名字排序。
 */
servers: Array<AccountMcpServer>, conflicts: Array<AccountMcpConflict>, 
/**
 * 本次改写了哪些账号（只读命令恒为空）。
 */
changed: Array<string>, 
/**
 * 提示（某个账号无法读取 · 本次未写入）。
 */
notes: Array<string>, };
type AccountNameArgs = { name: string, dryRun?: boolean, };
type AccountRef = { name: string, configDir: string, };
type AgentKind = string;
type AliasChange = { 
/**
 * 用户的配置文件（`~/.cc-monitor/profiles.toml`，本次不写入）。
 */
path: string, 
/**
 * 本次是否改动了别名文件或链接（内容未变 ⇒ 不写入任何字节）。
 */
changed: boolean, 
/**
 * 创建账号：新增的内置别名（如 `workcc` `workcct` `workcch`）。
 */
added: Array<string>, 
/**
 * 删除账号：随账号一并移除的内置别名。
 */
removed: Array<string>, 
/**
 * 创建账号：用户文件中已有同名配置段、覆盖了内置别名的那几个（以用户配置为准）。
 */
skipped: Array<string>, 
/**
 * 未能重新生成时的说明（例如配置文件整份损坏）；`None` = 一切正常。
 */
note: string | null, };
type AuthStyle = "bearer" | "x-api-key" | "none";
type FactBlocked = { why: FactWhy, until?: number, text: string, };
type FactWhy = "refused" | "overage" | "used" | "login" | "key" | "baseUntouched" | "billing" | "keyRejected" | "local";
type InterruptRow = { label: string, items: Array<string>, };
type KeyModels = { main?: string, small?: string, subagent?: string, };
type LoginAccountReq = { 
/**
 * 报了家 ⇒ 要与号表里那个号的家对得上，对不上 ⇒ `bad_args`（不照它起子命令）；缺 ⇒ 照号表。
 */
agent?: string, account: string, };
type LoginAgain = { again: LoginAgainHow, terminal: boolean, };
type LoginAgainHow = "paste" | "restart" | "none";
type LoginState = "ok" | "needsLogin" | "needsKey" | "baseUntouched";
type NoArgs = Record<symbol, never>;
type QuotaCell = { text: Words, tone: Tone, };
type QuotaKind = "sub" | "api";
type RotDone = Record<symbol, never>;
type RotJoin = "machine" | { "own": string };
type RotMate = { sid: string, title: string, account?: string, };
type RotPlate = { 
/**
 * 账号库中没有该账号 ⇒ 缺省（三端绘制为中性色，不按名字补一个看似真实的颜色）。
 */
color?: number, label: Words, text: Words, };
type RotPoolRow = { account: string, plate: RotPlate, sessions: Array<RotMate>, fullAt: string, resetsAt: string, };
type RotRemove = { enabled: boolean, why?: string, who?: string, };
type RotStale = { rev: string, };
type RotStrategyError = { line?: number, msg: string, };
type RotStrategyId = { id: string, };
type RotStrategyItem = { id: string, 
/**
 * 说明（文件开头的 `//` 注释，各行以 `\n` 连接、空行分段；无法解析 ⇒ 空）。标题即 `id`（文件名，§2.1）。
 */
description: string, 
/**
 * 说明的第一行（下拉框中的灰色文字；没有 ⇒ 空）。
 */
summary: string, rev: string, error?: RotStrategyError, 
/**
 * 能否删除（与 `rotation-strategy-delete` 拒绝时的判定相同）。
 */
remove: RotRemove, 
/**
 * 本机当前加载的就是这一份（「本机用」）。
 */
plan: boolean, 
/**
 * 文件头中未写时区（分时段按 UTC 计算）。
 */
tzUnknown: boolean, 
/**
 * 不是按编辑器当前版本保存的（代码或声明与编辑器当前版本不同）。
 */
hand: boolean, };
type RotStrategyRev = { rev: string, };
type RotTryDecision = { 
/**
 * 使用哪个账号（暂停发送 ⇒ 缺省）。
 */
pick?: string, 
/**
 * 暂停发送的截止时间（仅暂停发送时有）。
 */
holdUntil?: number, 
/**
 * 策略给出的顺序（当前愿意使用的账号）。
 */
order: Array<string>, 
/**
 * 每个账号一句说明（由策略写）。
 */
why: Array<RotTryRow>, 
/**
 * 该账号来自用户拖动排出的顺序。
 */
fromTemp: boolean, skipped: Array<string>, temp: Array<string>, nextNode?: number, 
/**
 * 策略本次判定出错（已走兜底路径）：原始信息。
 */
strategyError?: string, };
type RotTryLane = { account: string, segs: Array<RotTrySeg>, };
type RotTryRow = { account: string, why: string, };
type RotTrySeg = { from: number, to: number, sendable: boolean, reset: boolean, text: string, };
type RotTrySwitch = { at: number, 
/**
 * `at` 的时钟时间（`HH:MM`）。
 */
atText: string, account: string, };
type RotTryTick = { at: number, text: string, };
type RotTryTimeline = { 
/**
 * 之后每次切换到其他账号（时间轴上方的「16:07 work」等）。
 */
switches: Array<RotTrySwitch>, uses: Array<RotTryUse>, lanes: Array<RotTryLane>, truncated: boolean, 
/**
 * 当前时刻之后的整点刻度（推演 12 小时以内每 2 小时一个，更长时每 4 小时一个，按查看方机器的时钟）。
 */
ticks: Array<RotTryTick>, };
type RotTryUse = { from: number, to: number, account?: string, fromTemp: boolean, skipped: Array<string>, 
/**
 * 该段的文字：账号名 · 暂停发送的说明。
 */
text: string, };
type SlotShow = { slot: string, pct?: number, resetsAt?: number, 
/**
 * 用满：该窗口用量达到 100% 且尚未重置（显示 `✕`；被拒但未用满显示「{pct}% · 被拒」）。未用满 ⇒ 缺省。
 */
full?: boolean, 
/**
 * 该项的文字（唯一写法 `slot_words`：超额兜底中 `超额` · 该窗口已过重置时间 `读取中` / `未读到` · 无数据 `—` · 用满 `✕` · 被拒未用满 `58% · 被拒` · 否则 `58%`）。
 */
text: string, 
/**
 * 该项的语气：用满 · 被拒 ⇒ `fail`；超额兜底中 · 起限制作用的窗口即将用满 ⇒ `warn`；否则 `plain`。
 */
tone: "plain" | "fail" | "warn", 
/**
 * 该项对应窗口「1% ≈ 多少用量」的文字（`1% ≈ 2.1M`，同 [`WindowShow::per_pct_text`]）；无法测算 ⇒ 缺省。
 */
perPctText?: string, };
type Tone = "plain" | "fail" | "now" | "need" | "warn" | "busy" | "offline";
type Usage = { 
/**
 * 显示的是哪个语义位（起限制作用的那个；响应未指明 ⇒ `5h`）；按量计费账号 ⇒ 缺省。
 */
slot?: string, 
/**
 * 该语义位的文字（`5h`）；按量计费账号 ⇒ 缺省。
 */
window?: string, 
/**
 * 用量项（`63%` · `✕` · `超额` · `—` · `被拒` · `按量`）。
 */
value: string, 
/**
 * 被拒时的重置时间（`↻19:00`，后端生成显示状态时按时钟写入）；没有 ⇒ 缺省。
 */
reset?: string, 
/**
 * 拼成的一句（`5h 63%` · `5h ✕ ↻19:00` · `按量`）：用于下拉项右侧 · 切换按钮。
 */
text: string, 
/**
 * 语气：用满 · 被拒 ⇒ `fail`；超额兜底中 · 即将用满 ⇒ `warn`；否则 `plain`。
 */
tone: "plain" | "fail" | "warn", };
type WinFact = { key: string, span: number, open: boolean, used: number, resets?: number, rate?: number, 
/**
 * 该窗口「1% ≈ 多少用量」（折合输入 token；同额度账中的对应字段）：无法测算 ⇒ 缺省。
 */
tokensPerPct?: number, };
type Words = string;
```
