<!-- 生成物，勿手改：由 tests/backend/protocol_doc_gen.rs 从代码生成。重新生成：在 src/backend 下运行 cargo test --lib -- protocol_doc_gen，再运行 bash tests/scripts/bless-golden.sh 拷回 -->

# bus：命令参考

功能 `bus` 登记的 7 条入方向命令，各字段由代码生成。

## 目录

- `bus-list`：谁在线 + 各自待读多少
- `bus-send`：发一封信：核信封、照规矩收进收件箱
- `bus-inbox`：只读看一个 agent 收件箱的尾巴
- `bus-peek`：读新信（不推已读位置）
- `bus-commit`：推已读位置（比令牌）
- `bus-unread`：未读几封
- `hooks-diag`：cc-bus 钩子诊断

## 命令

请求与响应的信封、CLI 的调用方式与协议级错误码见同目录 [SKILL.md](SKILL.md) 的「信封与协议级码」一节。每条命令下方是其请求参数与响应由 Rust 生成的 TS 声明（连同引用到的类型）；多条命令共用的类型只在文末「共用类型」中出现一次。

#### `bus-list`

谁在线 + 各自待读多少。

不接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --bus-list` · 写入语义：只读（幂等，可安全重试）

请求参数 `NoArgs` · 响应 `BusList`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/bus/TypedCommands.ts`）：

```ts
type BusAgent = { 
/**
 * 会话 id（收件人就写它）。
 */
id: string, 
/**
 * 叫它什么（出口照摆）：这台有它的记录 ⇒ 会话标题；没有 ⇒ 照实就是会话 id。
 */
title: string, 
/**
 * 待读条数。
 */
unread: number, 
/**
 * 这条会话此刻活着没有：`true` / `false` / `null`（判不了，**不是**「不在」）。
 */
live: boolean | null, };
type BusList = { agents: Array<BusAgent>, 
/**
 * 名单上方那一句（登记几个 · 登记的不一定在线），界面照抄。
 */
summary: string, };
```

用到的共用类型（见文末「共用类型」）：`NoArgs`

错误码：`bad_args` · `failed`

#### `bus-send`

发一封信：核信封、照规矩收进收件箱。

接受 `args` · 可取消 · CLI：`ccm -- --bus-send` · 写入语义：带幂等键（请求参数 `id` 是发起方生成的编号；相同编号的重复请求返回首次执行的结果）

请求参数 `BusEnvelopeReq` · 响应 `BusSent`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/bus/TypedCommands.ts`）：

```ts
type BusEnvelopeReq = { 
/**
 * 信件编号：发信端每封现铸一个，结果不知道时照原编号再交；收件那台按它判重放、规范信封的 id 就是它。
 */
id: string, 
/**
 * 发件人：会话 id。
 */
from: string, 
/**
 * 收件人：会话 id。
 */
to: string, 
/**
 * 收件会话在哪台（机器表里的名字）。缺 ⇒ 本机；别台 ⇒ 经跨台那一跳交给那台收（`dial::remote_ask::hop`）。
 */
machine?: Machine, 
/**
 * 1 ⇒ 敲门（对方闲着才送）；2 ⇒ 只进收件箱。缺 ⇒ 2。
 */
tier?: number, 
/**
 * 这一封是做什么的（线上码；写错的码在解入参那一下就拒）。
 */
act: BusAct, 
/**
 * 一行，不超过 80 字。
 */
title: string, 
/**
 * 接在哪一条后面（消息 id）；答 · 交回 · 更正必带。
 */
re?: string | null, 
/**
 * 引用，只核前缀形状。缺 ⇒ 没有引用。
 */
refs?: Array<string> | null, 
/**
 * 正文，不超过 1200 字节（长的写成文件，给路径）。缺 ⇒ 只有标题。
 */
text?: string | null, };
type BusSent = { id: string, 
/**
 * `true` ⇒ 这个编号早先已收下（重放）：这一趟没投、没敲，原样回那一封的结局。
 */
replay: boolean, };
type Machine = string;
```

用到的共用类型（见文末「共用类型」）：`BusAct`

错误码：`bad_args` · `bad_from` · `bad_to` · `bad_tier` · `bad_title` · `need_re` · `bad_re` · `bad_ref` · `too_long` · `not_same_group` · `no_roster` · `duplicate` · `throttled` · `io_failed` · `offline` · `unsure`

#### `bus-inbox`

只读看一个 agent 收件箱的尾巴。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --bus-inbox` · 写入语义：只读（幂等，可安全重试）

请求参数 `BusInboxReq` · 响应 `BusInbox`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/bus/TypedCommands.ts`）：

```ts
type BusInbox = { messages: Array<BusInboxItem>, 
/**
 * 读不懂的行数（不是规范信封的也算）。
 */
skipped: number, 
/**
 * 回显超过 4 MiB ⇒ 保尾，`true`。
 */
truncated: boolean, };
type BusInboxItem = { 
/**
 * 动作码显示成的那个词（问 · 答 · 请求 · 告知 · 交回 · 更正）。
 */
act_said: string, 
/**
 * 收件箱里那一行给人看的字（时刻 · 发件人 · 动作词 · 标题 · 正文；缺的那格写「—」），界面照抄。
 */
line: string, 
/**
 * 消息 id（`re` · `msg:` 引的就是它）。
 */
id: string, 
/**
 * 时间（UTC，`YYYY-MM-DDTHH:MM:SSZ`）。
 */
ts: string, 
/**
 * 发件人（会话 id）。
 */
from: string, 
/**
 * 收件人（会话 id）。
 */
to: string, 
/**
 * 1 ⇒ 敲门（对方闲着才送）；2 ⇒ 只进收件箱。
 */
tier: number, 
/**
 * 这一封是做什么的（线上码）。
 */
act: BusAct, 
/**
 * 标题（一行）。
 */
title: string, 
/**
 * 接在哪一条后面（消息 id），没有 ⇒ `null`。
 */
re: string | null, 
/**
 * 引用（路径 · `pb:` · `msg:` · `commit:` · URL）。
 */
refs: Array<string>, 
/**
 * 正文。
 */
text: string, };
type BusInboxReq = { 
/**
 * 先过形状判定，不过 ⇒ `bad_id`。
 */
id: string, 
/**
 * 1..=2000，缺 ⇒ 200。
 */
lines?: number, };
```

用到的共用类型（见文末「共用类型」）：`BusAct`

错误码：`bad_args` · `bad_id` · `failed`

#### `bus-peek`

读新信（不推已读位置）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --bus-peek` · 写入语义：只读（幂等，可安全重试）

请求参数 `BusPeekReq` · 响应 `BusPeeked`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/bus/TypedCommands.ts`）：

```ts
type BusPeekReq = { 
/**
 * 会话 id（先过形状判定）。
 */
id: string, 
/**
 * 这一段最多几封（分段排空积压）；缺 ⇒ 不分段。
 */
max_lines?: number, };
type BusPeeked = { text: string, token: string | null, 
/**
 * 这一段几封。
 */
count: number, 
/**
 * 读不懂、跳过的几行（它们不会再出现）。
 */
skipped: number, };
```

错误码：`bad_args` · `bad_id` · `failed`

#### `bus-commit`

推已读位置（比令牌）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --bus-commit` · 写入语义：条件写入（请求参数 `token` 携带从所属机器读到的版本标识，不一致时返回 `stale` 等错误码）

请求参数 `BusCommitReq` · 响应 `BusCommitted`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/bus/TypedCommands.ts`）：

```ts
type BusCommitReq = { id: string, 
/**
 * `bus-peek` 给的令牌。
 */
token: string, };
type BusCommitted = { read: number, };
```

错误码：`bad_args` · `bad_id` · `bad_token` · `stale` · `changed` · `io_failed`

#### `bus-unread`

未读几封。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --bus-unread` · 写入语义：只读（幂等，可安全重试）

请求参数 `BusUnreadReq` · 响应 `BusUnread`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/bus/TypedCommands.ts`）：

```ts
type BusUnread = { unread: number, };
type BusUnreadReq = { id: string, };
```

错误码：`bad_args` · `bad_id` · `failed`

#### `hooks-diag`

cc-bus 钩子诊断。

不接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --hooks-diag` · 写入语义：只读（幂等，可安全重试）

请求参数 `NoArgs` · 响应 `HooksReport`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/bus/TypedCommands.ts`）：

```ts
type FamilyHooks = { 
/**
 * 那一家（注册表 `kind`）。
 */
kind: string, 
/**
 * 那一家给人看的名字。
 */
name: string, diagnosis: HooksDiagnosis, 
/**
 * 要合并进那份钩子文件的内容；这台的 cc-bus 没装（入口不在）· 跑不了 ⇒ `None`。
 */
snippet: string | null, 
/**
 * 读的是哪份钩子文件（这台后端看到的路径）。
 */
source: string, 
/**
 * 那一家声明了信任（足迹面 `hook_trust`）且有一条要判的命令 ⇒ 那一条的信任；不声明 ⇒ `None`。
 */
trust: HookTrustDiagnosis | null, };
type HookState = { "kind": "not-installed" } | { "kind": "installed-via-path", command: string, } | { "kind": "installed-at-path", command: string, path: string, } | { "kind": "path-missing", command: string, path: string, } | { "kind": "unknown", command: string, };
type HookTone = "ok" | "bad" | "unknown";
type HookTrustDiagnosis = { trusted: boolean, said: Words, tone: HookTone, 
/**
 * 信任记在哪份文件（这台后端看到的路径）。
 */
file: string, 
/**
 * 没对上 ⇒ 要并进那份文件的那一段（键与值照那一家的算法算好）；对上 ⇒ `None`。
 */
line: string | null, };
type HooksDiagnosis = { stop: HookState, said: Words, tone: HookTone, note: string, };
type HooksReport = { 
/**
 * 这台跑得了 cc-bus（它要 tmux）；跑不了 ⇒ 不给要加的内容，界面只说这台不支持自动收信。
 */
supported: boolean, 
/**
 * 足迹面声明了收信钩子的每一家各一份（照注册表次序）。
 */
families: Array<FamilyHooks>, };
type Words = string;
```

用到的共用类型（见文末「共用类型」）：`NoArgs`

错误码：`bad_args` · `too_large`

## 共用类型

```ts
type BusAct = "ask" | "answer" | "request" | "inform" | "handback" | "correct";
type NoArgs = Record<symbol, never>;
```
