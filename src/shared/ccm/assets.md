<!-- 生成物，勿手改：由 tests/backend/protocol_doc_gen.rs 从代码生成。重新生成：在 src/backend 下运行 cargo test --lib -- protocol_doc_gen，再运行 bash tests/scripts/bless-golden.sh 拷回 -->

# assets：命令参考

功能 `assets` 登记的 20 条入方向命令，各字段由代码生成。

## 目录

- `assets-catalog`：本机立即扫描一次并记录，返回完整资产目录 ＋「本机缺少什么」
- `assets-catalog-merge`：把另一台后端的整份目录并进来
- `assets-sync`：本机常驻后端沿池里那条 SSH 同步资产目录
- `skill-read`：读取来源机器上的一个 skill
- `skill-install-plan`：在目标机器上判断 skill 能否安装
- `mcp-read`：本机的 MCP 列表视图数据
- `plugin-install`：通过该 agent 的插件命令把一个插件安装到本机
- `ext-hub-preview`：安装到多台机器前的预览卡片：本机后端作为枢纽，向各机器查询并合并
- `ext-hub-apply`：安装到多台机器，本机后端作为枢纽；各机器分别返回结果
- `ext-list`：设置「扩展」页那张表
- `ext-list-here`：设置「扩展」页表格中本机的部分（不查询可达表）
- `ext-note-set`：写 / 改 / 清一个扩展的备注
- `ext-uninstall-preview`：从本机卸载一个扩展前的预览卡片
- `ext-uninstall-apply`：从本机卸载一个扩展
- `mcp-project-revert`：把 cc-monitor 修改过的一份项目 MCP 配置恢复为修改前的原文
- `mcp-project-forget`：不再列出 cc-monitor 改过、之后又被改过的一份项目 MCP 配置
- `mcp-sync-source`：安装到其他机器时的来源条目
- `mcp-sync-preview`：在目标机器上预览安装后的条目
- `mcp-sync-apply`：在目标机器上写入该条目
- `skill-install-apply`：在目标机器上写入勾选的 skill 文件

## 命令

请求与响应的信封、CLI 的调用方式与协议级错误码见同目录 [SKILL.md](SKILL.md) 的「信封与协议级码」一节。每条命令下方是其请求参数与响应由 Rust 生成的 TS 声明（连同引用到的类型）；多条命令共用的类型只在文末「共用类型」中出现一次。

#### `assets-catalog`

本机立即扫描一次并记录，返回完整资产目录 ＋「本机缺少什么」。

不接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --assets-catalog` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `AssetsCatalogReq` · 响应 `CatalogReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/assets/TypedCommands.ts`）：

```ts
type AssetsCatalogReq = Record<symbol, never>;
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `CatalogAsset` · `CatalogFrom` · `CatalogMachine` · `CatalogNote` · `CatalogReply` · `CatalogRow` · `ExtKind` · `OwnSet`

错误码：`bad_args` · `catalog_unreadable` · `io_failed`

#### `assets-catalog-merge`

把另一台后端的整份目录并进来。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --assets-catalog-merge` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `AssetsCatalogMergeReq` · 响应 `CatalogReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/assets/TypedCommands.ts`）：

```ts
type AssetsCatalogMergeReq = { catalog: CatalogIn, };
type CatalogIn = { machines: Array<CatalogMachine>, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `CatalogAsset` · `CatalogFrom` · `CatalogMachine` · `CatalogNote` · `CatalogReply` · `CatalogRow` · `ExtKind` · `OwnSet`

错误码：`bad_args` · `catalog_unreadable` · `io_failed`

#### `assets-sync`

本机常驻后端沿池里那条 SSH 同步资产目录。

接受 `args` · 可取消 · CLI：`ccm -- --assets-sync` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `AssetsSyncReq` · 响应 `AssetsSynced`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/assets/TypedCommands.ts`）：

```ts
type AssetsSyncReq = { 
/**
 * 该机器的名字。
 */
origin?: string, };
type AssetsSyncRow = { 
/**
 * 该机器的名字。
 */
origin: Machine, 
/**
 * 该机器目录的 `self`（未拉取成功 ⇒ `null`）。
 */
peer: string | null, 
/**
 * 本机目录是否因本次同步而改变。
 */
changed: boolean, 
/**
 * 推送了几份机器快照。
 */
pushed: number, 
/**
 * 本次同步中未完成的部分（`null` ＝ 全部完成）。
 */
error: string | null, 
/**
 * 推送写出之后连接断开（无法确定对方是否已合并，`error` 为「结果未知」的说明）；拉取失败 · 合并失败 ⇒ false。
 */
unsure: boolean, };
type AssetsSynced = { 
/**
 * 本机目录的 ID（开始时现扫一次得到）—— 界面据此把目录中本机的那一项对应回 `<local>`。
 */
self: string, synced: Array<AssetsSyncRow>, 
/**
 * 本机连接的各机器 `[{origin, machine}]`：`machine` 是该机器目录的 ID（从未拉取成功 ⇒ `null`）。
 */
reach: Array<ReachRow>, };
type Machine = string;
type ReachRow = { 
/**
 * 该机器的名字。
 */
origin: Machine, 
/**
 * 对方的资产目录 ID。
 */
machine: string | null, };
```

错误码：`bad_args` · `io_failed` · `unreachable` · `unknown_machine`

#### `skill-read`

读取来源机器上的一个 skill。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --skill-read` · 写入语义：只读（幂等，可安全重试）

请求参数 `SkillReadReq` · 响应 `SkillRead`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/assets/TypedCommands.ts`）：

```ts
type SkillRead = { 
/**
 * 这台 skill 的根。
 */
root: string, 
/**
 * 这个 skill 的目录（绝对路径）。
 */
dir: string, files: Array<SkillReadFile>, 
/**
 * 没读的那几处（指向目录的链接 / 特殊文件）。
 */
skipped: Array<string>, };
type SkillReadFile = { 
/**
 * skill 里的相对路径（`/` 分段）。
 */
path: string, 
/**
 * 原文；不是文本 / 太大 / 读不出来 ⇒ `null`（这一个装不过去），原因在 `why`。
 */
text: string | null, bytes: number, exec: boolean, why: string | null, };
type SkillReadReq = { 
/**
 * skill 的目录名（一段：不许分隔符 / `..` / 点开头）。
 */
name: string, project: string | null, 
/**
 * 问哪一家的（线上的 kind）；缺 ⇒ 默认那一家（旧对端照收；不指名那一形不写它，对面拒多出来的键）。
 */
agent?: AgentKind, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind`

错误码：`bad_args` · `io_failed` · `not_found` · `too_large`

#### `skill-install-plan`

在目标机器上判断 skill 能否安装。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --skill-install-plan` · 写入语义：只读（幂等，可安全重试）

请求参数 `SkillPlanReq` · 响应 `SkillPlan`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/assets/TypedCommands.ts`）：

```ts
type SkillLedgerFile = { digest: string, created: boolean, };
type SkillPlan = { root: string, dir: string, 
/**
 * 写的时候 `Door::put` 用的 `root`。
 */
base: string, 
/**
 * 写的时候 `Door::put` 用的相对前缀：`rel` = `<prefix>/<path>`。
 */
prefix: string, rows: Array<SkillPlanRow>, target: Array<SkillTargetFile>, 
/**
 * 没给 `take` ⇒ `null`；给了 ⇒ 真要写的路径（排序）。
 */
write: Array<string> | null, 
/**
 * 没给 `take` ⇒ `null`。
 */
ledger: { [key in string]: SkillLedgerFile } | null, };
type SkillPlanReq = { name: string, source: Array<SkillSourceFile>, project: string | null, take: Array<string> | null, overwrite: Array<string> | null, 
/**
 * 问哪一家的（线上的 kind）；缺 ⇒ 默认那一家（旧对端照收；不指名那一形不写它，对面拒多出来的键）。
 */
agent?: AgentKind, };
type SkillPlanRow = { path: string, state: string, suspects: Array<SkillSuspect>, 
/**
 * 这台那一份盖不了（读不出原文 / 不是普通文件）的原因。
 */
blocked: string | null, };
type SkillSuspect = { kind: string, value: string, there: string | null, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `SkillSourceFile` · `SkillTargetFile`

错误码：`bad_args` · `bad_file` · `io_failed` · `needs_consent` · `too_large`

#### `mcp-read`

本机的 MCP 列表视图数据。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --mcp-read` · 写入语义：只读（幂等，可安全重试）

请求参数 `McpReadReq` · 响应 `McpReadReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/assets/TypedCommands.ts`）：

```ts
type LoginStartReq = { "kind": "account", agent?: AgentKind, account: string, } | { "kind": "mcp", agent: AgentKind, account: string | null, server: string, projectDir: string | null, };
type ManualFix = { command: string, args: LoginStartReq, };
type McpFailedMark = { said: string, tip: string, detail: string | null, };
type McpHeldMark = { said: string, tip: string | null, };
type McpLoginFix = { 
/**
 * 在哪个号里；没设账号的那一份 ⇒ `null`。
 */
account: string | null, 
/**
 * 在 app 里登：`login-start {kind: mcp}`；那一家不在 app 里登 MCP ⇒ `null`。
 */
fix: ManualFix | null, 
/**
 * `fix` 为 `null` 时必有：为什么没有解法（写好的那一句）；有 `fix` ⇒ 缺。
 */
why?: string, };
type McpLoginMark = { said: string, tip: string, fix: Array<McpLoginFix>, };
type McpMark = "needsLogin" | "failed";
type McpReadEntry = { 
/**
 * 哪一家的（线上的 kind）；默认那一家 ⇒ 缺（同扩展页那一行 `ExtRow.agent`）；界面照名字与家一起挑。
 */
agent?: AgentKind, 
/**
 * 闭集 `user` · `local` · `project`（适配层那一格写的）。
 */
scope: "user" | "local" | "project", name: string, 
/**
 * 那一条配置原样（未知字段不丢）。
 */
server: unknown, 
/**
 * 读自哪一份文件（几个号合成的一条 ⇒ 头一个号那一份）。
 */
sourcePath: string, 
/**
 * 出自哪几个号（账号库里的名字，排好序）：用户级 · 本地级同名同配置的几号合成这一条；没设账号的那一份 · 不在哪个号家里的 ⇒ 缺。
 */
accounts?: Array<string>, 
/**
 * 同一 scope 同名、各号配置却不一样 ⇒ `true`（这几条照实分开列、各带各的号）；一致 ⇒ 缺。
 */
mismatch?: boolean, 
/**
 * 「在哪几个号里 · 各号不一致」写好的字（界面照抄）；没号名又一致 ⇒ 缺。
 */
held?: McpHeldMark, 
/**
 * 配置层只说三种：`needsLogin` · `disabled` · `unknown`（不说连上了）。
 */
status: "needsLogin" | "disabled" | "unknown", 
/**
 * 小标画哪一种：断开压过需登录；都没有 ⇒ `null`（只说装了，不说连上了）。
 */
mark: McpMark | null, login: McpLoginMark | null, failed: McpFailedMark | null, };
type McpReadReply = { entries: Array<McpReadEntry>, };
type McpReadReq = { 
/**
 * 项目目录（绝对路径；缺 · `null` ⇒ 不看项目那一段）。
 */
projectDir?: string, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind`

错误码：`bad_args` · `too_large`

#### `plugin-install`

通过该 agent 的插件命令把一个插件安装到本机。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --plugin-install` · 写入语义：动作（不自动重试）

请求参数 `PluginInstallReq` · 响应 `ExtDone`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/assets/TypedCommands.ts`）：

```ts
type PluginInstallReq = { name: string, 
/**
 * 哪一家的（线上的 kind）；缺 ⇒ 默认那一家（不指名那一形不写它）。
 */
agent?: AgentKind, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `ExtDone`

错误码：`bad_args` · `child_timed_out` · `io_failed` · `refused`

#### `ext-hub-preview`

安装到多台机器前的预览卡片：本机后端作为枢纽，向各机器查询并合并。

接受 `args` · 可取消 · 仅在流上可用 · 写入语义：只读（幂等，可安全重试）

请求参数 `HubReq` · 响应 `HubPreview`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/assets/TypedCommands.ts`）：

```ts
type ExtCard = { kind: ExtKind, name: string, 
/**
 * 被写那台上的落点（skill 目录 / MCP 配置文件）。
 */
path: string, 
/**
 * 要写的那几个（skill：目录里的相对路径；MCP：那份配置文件）。
 */
writes: Array<string>, 
/**
 * 装上之后和现在一样（没什么可写）。
 */
unchanged: boolean, 
/**
 * 要留意的几件（说人话）。
 */
suspects: Array<string>, 
/**
 * 装不了的原因（有它就不给确认）。
 */
stop: string | null, 
/**
 * MCP：装上之后那一条（待填的值是 `null`）。
 */
config: string | null, slots: Array<ExtSlot>, tokens: ExtTokens, };
type HubMachineCard = { to: string | null, name: string, card: ExtCard | null, 
/**
 * 会写的文件那一行（MCP：那份配置文件 ＋ 键；skill：目录 ＋ 要写的几个）。
 */
files: Array<string>, error: string | null, detail: string | null, };
type HubPreview = { 
/**
 * 各台能装的各处并起来：勾上的每台都能装才 `ok`。
 */
places: Array<ExtTarget>, 
/**
 * 共用的那一处（没有每台都能装的 ⇒ `null`）。
 */
place: ExtLoc | null, slots: Array<HubSlot>, machines: Array<HubMachineCard>, };
type HubReq = { kind: ExtKind, name: string, to: Array<string | null>, place: ExtLoc | null, 
/**
 * 问哪一家的（线上的 kind）；缺 ⇒ 默认那一家（旧对端照收；不指名那一形不写它，对面拒多出来的键）。
 */
agent?: AgentKind, 
/**
 * 那一行的来源键（`ExtRow::source` 的 `key`）：同名几个来源照它认表那一行；行上没有 ⇒ 缺。
 */
source?: string, };
type HubSlot = { field: string, key: string, kept: Array<string>, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `ExtKind` · `ExtLoc` · `ExtSlot` · `ExtTarget` · `ExtTokens`

错误码：`bad_args` · `missing` · `catalog_unreadable` · `io_failed`

#### `ext-hub-apply`

安装到多台机器，本机后端作为枢纽；各机器分别返回结果。

接受 `args` · 可取消 · 仅在流上可用 · 写入语义：条件写入（请求参数 `tokens` 携带从所属机器读到的版本标识，不一致时返回 `stale` 等错误码）

请求参数 `HubApplyReq` · 响应 `HubApplied`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/assets/TypedCommands.ts`）：

```ts
type HubApplied = { machines: Array<HubMachineDone>, };
type HubApplyReq = { kind: ExtKind, name: string, to: Array<string | null>, place: ExtLoc | null, tokens: { [key in string]: ExtTokens }, fill: { [key in string]: { [key in string]: string } }, 
/**
 * 问哪一家的（线上的 kind）；缺 ⇒ 默认那一家（旧对端照收；不指名那一形不写它，对面拒多出来的键）。
 */
agent?: AgentKind, 
/**
 * 同 [`HubReq::source`]。
 */
source?: string, };
type HubMachineDone = { to: string | null, name: string, done: ExtDone | null, error: string | null, detail: string | null, unsure: boolean, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `ExtDone` · `ExtKind` · `ExtLoc` · `ExtTokens`

错误码：`bad_args` · `missing` · `catalog_unreadable` · `io_failed`

#### `ext-list`

设置「扩展」页那张表。

接受 `args` · 可取消 · 接受 `view`（整个响应为 `ext_list`） · 仅在流上可用 · 写入语义：只读（幂等，可安全重试）

请求参数 `ExtListReq` · 响应 `ExtList`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/assets/TypedCommands.ts`）：

用到的共用类型（见文末「共用类型」）：`AgentKind` · `ExtBring` · `ExtCell` · `ExtDetail` · `ExtKind` · `ExtKnown` · `ExtLegend` · `ExtList` · `ExtListReq` · `ExtLoc` · `ExtMachine` · `ExtPlace` · `ExtRow` · `ExtScope` · `ExtSource` · `ExtState` · `ExtTarget`

错误码：`bad_args` · `catalog_unreadable` · `io_failed`

#### `ext-list-here`

设置「扩展」页表格中本机的部分（不查询可达表）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 接受 `view`（整个响应为 `ext_list`） · CLI：`ccm -- --ext-list-here` · 写入语义：只读（幂等，可安全重试）

请求参数 `ExtListReq` · 响应 `ExtList`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/assets/TypedCommands.ts`）：

用到的共用类型（见文末「共用类型」）：`AgentKind` · `ExtBring` · `ExtCell` · `ExtDetail` · `ExtKind` · `ExtKnown` · `ExtLegend` · `ExtList` · `ExtListReq` · `ExtLoc` · `ExtMachine` · `ExtPlace` · `ExtRow` · `ExtScope` · `ExtSource` · `ExtState` · `ExtTarget`

错误码：`bad_args` · `catalog_unreadable` · `io_failed`

#### `ext-note-set`

写 / 改 / 清一个扩展的备注。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --ext-note-set` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `ExtNoteReq` · 响应 `ExtNote`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/assets/TypedCommands.ts`）：

```ts
type ExtNote = { note: string | null, };
type ExtNoteReq = { kind: ExtKind, name: string, 
/**
 * 哪一家那一行的（线上的 kind）；缺 ⇒ 默认那一家。先规整（指名默认那一家 ⇒ 同缺；认不出 ⇒ `bad_args`），
 * 条目键照规整后的家带（与表里那一行读的同一个）。
 */
agent?: AgentKind, 
/**
 * 那一行的来源键（`ExtRow::source` 的 `key`）：同名插件几个来源各记各的备注；行上没有 ⇒ 缺。
 */
source?: string, 
/**
 * 备注正文（首尾空白去掉；空串 = 清掉；最长 [`NOTE_MAX_CHARS`] 字，超了拒、不截断）。
 */
text: string, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `ExtKind`

错误码：`bad_args` · `catalog_unreadable` · `io_failed`

#### `ext-uninstall-preview`

从本机卸载一个扩展前的预览卡片。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --ext-uninstall-preview` · 写入语义：只读（幂等，可安全重试）

请求参数 `ExtUninstallReq` · 响应 `ExtUninstallCard`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/assets/TypedCommands.ts`）：

```ts
type ExtUninstallCard = { kind: ExtKind, name: string, 
/**
 * 卸的是哪一家的（照请求；默认那一家 ⇒ 缺）。
 */
agent?: AgentKind, path: string, 
/**
 * cc-monitor 装的（装记录里有）。
 */
recorded: boolean, 
/**
 * 要删的那几个（skill：相对路径；MCP：那份配置文件里的那一条；插件：那个插件的名字）。
 */
files: Array<string>, 
/**
 * 删之前先放到哪（不是 cc-monitor 装的才有）。
 */
backup: string | null, 
/**
 * 这一趟会做什么（说人话：装的 / 不是装的 · 改过没有 · 删了回不回得去）。
 */
said: string, token: string, };
type ExtUninstallReq = { kind: ExtKind, name: string, 
/**
 * 卸哪一家的（线上的 kind）；缺 ⇒ 默认那一家（指名默认那一家同缺）。
 */
agent?: AgentKind, 
/**
 * 插件：那一行的来源键（[`ExtSource::key`]），照它找那一条；插件不带 ⇒ `bad_args`。别的种类不看它。
 */
source?: string, 
/**
 * 在这台哪一级（项目目录须是这台上的绝对路径）。
 */
at: ExtLoc, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `ExtKind` · `ExtLoc`

错误码：`bad_args` · `bad_file` · `bad_path` · `io_failed` · `ledger_unreadable` · `not_found` · `refused`

#### `ext-uninstall-apply`

从本机卸载一个扩展。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --ext-uninstall-apply` · 写入语义：条件写入（请求参数 `token` 携带从所属机器读到的版本标识，不一致时返回 `stale` 等错误码）

请求参数 `ExtUninstallApplyReq` · 响应 `ExtDone`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/assets/TypedCommands.ts`）：

```ts
type ExtUninstallApplyReq = { kind: ExtKind, name: string, 
/**
 * 卸哪一家的（线上的 kind）；缺 ⇒ 默认那一家（指名默认那一家同缺）。
 */
agent?: AgentKind, 
/**
 * 同 [`ExtUninstallReq::source`]。
 */
source?: string, at: ExtLoc, token: string, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `ExtDone` · `ExtKind` · `ExtLoc`

错误码：`bad_args` · `bad_file` · `bad_path` · `io_failed` · `ledger_unreadable` · `needs_consent` · `not_found` · `refused` · `stale`

#### `mcp-project-revert`

把 cc-monitor 修改过的一份项目 MCP 配置恢复为修改前的原文。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --mcp-project-revert` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `McpRevertReq` · 响应 `McpReverted`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/assets/TypedCommands.ts`）：

```ts
type McpRevertReq = { file: string, };
type McpReverted = { 
/**
 * 那份配置文件。
 */
path: string, 
/**
 * 改之前没有那份文件 ⇒ 撤回是删掉它。
 */
removed: boolean, };
```

错误码：`bad_args` · `not_found` · `stale` · `refused` · `ledger_unreadable` · `io_failed`

#### `mcp-project-forget`

不再列出 cc-monitor 改过、之后又被改过的一份项目 MCP 配置。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --mcp-project-forget` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `McpForgetReq` · 响应 `McpForgotten`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/assets/TypedCommands.ts`）：

```ts
type McpForgetReq = { file: string, };
type McpForgotten = { 
/**
 * 那份配置文件（一个字节没动）。
 */
path: string, };
```

错误码：`bad_args` · `not_found` · `stale` · `ledger_unreadable` · `io_failed`

#### `mcp-sync-source`

安装到其他机器时的来源条目。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --mcp-sync-source` · 写入语义：只读（幂等，可安全重试）

请求参数 `McpSourceReq` · 响应 `McpSource`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/assets/TypedCommands.ts`）：

```ts
type McpSource = { 
/**
 * 读的是哪一份。
 */
path: string, 
/**
 * 那一条；`env` / `headers` 的值在这台就换成 `null`。
 */
def: unknown, slots: Array<McpSourceSlot>, 
/**
 * 按原样那一条（含密钥值）算的记号。
 */
token: string, };
type McpSourceReq = { name: string, at: ExtLoc, 
/**
 * 问哪一家的（线上的 kind）；缺 ⇒ 默认那一家（旧对端照收；不指名那一形不写它，对面拒多出来的键）。
 */
agent?: AgentKind, };
type McpSourceSlot = { 
/**
 * `env` · `headers`。
 */
field: string, key: string, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `ExtLoc`

错误码：`bad_args` · `bad_file` · `bad_path` · `io_failed` · `missing` · `refused`

#### `mcp-sync-preview`

在目标机器上预览安装后的条目。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --mcp-sync-preview` · 写入语义：只读（幂等，可安全重试）

请求参数 `McpPreviewReq` · 响应 `McpPreview`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/assets/TypedCommands.ts`）：

```ts
type McpPreview = { 
/**
 * 这台那份的路径。
 */
path: string, 
/**
 * `new` · `same` · `differs`。
 */
state: string, def: unknown, slots: Array<ExtSlot>, suspects: Array<McpSuspect>, 
/**
 * 这台那份的记号（不存在 ⇒ `null`）—— 写的时候原样交回。
 */
target: string | null, };
type McpPreviewReq = { name: string, at: ExtLoc, def: unknown, 
/**
 * 问哪一家的（同 [`McpSourceReq::agent`]）。
 */
agent?: AgentKind, };
type McpSuspect = { kind: string, field: string, value: string, there: string | null, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `ExtLoc` · `ExtSlot`

错误码：`bad_args` · `bad_file` · `bad_path` · `refused`

#### `mcp-sync-apply`

在目标机器上写入该条目。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --mcp-sync-apply` · 写入语义：动作（不自动重试）

请求参数 `McpApplyReq` · 响应 `McpApplied`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/assets/TypedCommands.ts`）：

```ts
type McpApplied = { path: string, 
/**
 * 真写了吗（与原有那一条逐字相同 ⇒ `false`）。
 */
written: boolean, recordFailed: string | null, };
type McpApplyReq = { name: string, at: ExtLoc, def: unknown, fill: { [key in string]: { [key in string]: string } } | null, target: string | null, 
/**
 * 问哪一家的（同 [`McpSourceReq::agent`]）。
 */
agent?: AgentKind, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `ExtLoc`

错误码：`bad_args` · `bad_file` · `bad_path` · `needs_input` · `refused` · `stale`

#### `skill-install-apply`

在目标机器上写入勾选的 skill 文件。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --skill-install-apply` · 写入语义：条件写入（请求参数 `target` 携带从所属机器读到的版本标识，不一致时返回 `stale` 等错误码）

请求参数 `SkillApplyReq` · 响应 `SkillApplied`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/assets/TypedCommands.ts`）：

```ts
type SkillApplied = { dir: string, 
/**
 * 真写成了的那几个（按写的顺序）。
 */
written: Array<string>, 
/**
 * 写成了但执行位没置上的那几个。
 */
chmodFailed: Array<string>, 
/**
 * 装记录没记下来时那一句（`null` = 记下了）。
 */
recordFailed: string | null, };
type SkillApplyReq = { name: string, project: string | null, source: Array<SkillSourceFile>, target: Array<SkillTargetFile>, take: Array<string> | null, overwrite: Array<string> | null, 
/**
 * 问哪一家的（线上的 kind）；缺 ⇒ 默认那一家（旧对端照收；不指名那一形不写它，对面拒多出来的键）。
 */
agent?: AgentKind, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `SkillSourceFile` · `SkillTargetFile`

错误码：`bad_args` · `bad_file` · `io_failed` · `needs_consent` · `stale` · `too_large`

## 共用类型

```ts
type AgentKind = string;
type CatalogAsset = { 
/**
 * 所属的 agent 类型（线上的 kind）；缺省 ⇒ 默认 agent 类型（兼容旧版对端的目录）。不同 agent 类型的同名条目各自独立，不冲突。
 */
agent?: AgentKind, kind: ExtKind, name: string, 
/**
 * 该机器上的项目目录（项目级）；`None` = 用户级。
 */
project?: string, 
/**
 * 条目在该机器上的位置（skill：所在目录；MCP：所在配置文件）。仅用于显示和「在文件窗口中打开」，不参与判定。
 */
dir?: string, digest: string, 
/**
 * 供显示的摘要（skill：description / 文件数 / 字节数；MCP：去掉密钥值后的定义；插件：市场 · 版本 · 说明 · 组成 · 启用状态的来源）。
 */
summary: unknown, 
/**
 * 已安装但已禁用（仅插件有此状态；缺省 ＝ 已启用）。
 */
off?: boolean, };
type CatalogFrom = { 
/**
 * 该机器目录的 ID。
 */
machine: string, 
/**
 * 该机器上的项目目录；用户级 ⇒ `null`。
 */
project: string | null, digest: string, summary: unknown, };
type CatalogMachine = { id: string, label: string, gen: number, seenAt: number, assets: Array<CatalogAsset>, projectDirs: Array<string>, notes: { [key in string]: CatalogNote }, sharedMcp: boolean, 
/**
 * 该机器自己的整套 ccm skill（按该机器启用的插件实时生成）：扩展页中 ccm 那一行的该列据此比较。
 * 旧版后端不携带 ⇒ 缺省（读取方改用本机的那一套比较，该分支在 6.0.0 删除）。
 */
ccm?: OwnSet, };
type CatalogNote = { text: string, rev: number, };
type CatalogReply = { 
/**
 * 本机的 ID。
 */
self: string, machines: Array<CatalogMachine>, rows: Array<CatalogRow>, 
/**
 * 本次扫描中无法读取的文件（每份一句说明）。
 */
problems: Array<string>, 
/**
 * 本次目录是否改变（改变时才写盘）。
 */
changed: boolean, 
/**
 * 目录文件在本机上的路径。
 */
path: string | null, };
type CatalogRow = { 
/**
 * 所属的 agent 类型（同 [`Asset::agent`]）：一行由（agent 类型, 条目类型, 名字）确定。
 */
agent?: AgentKind, kind: ExtKind, name: string, state: string, from: Array<CatalogFrom>, };
type ExtBring = { from: string | null, scope: ExtScope, targets: Array<ExtTarget>, };
type ExtCell = { 
/**
 * 表上那个点。
 */
state: ExtState, 
/**
 * 那个点那一句（悬停 · 抽屉里那台那一行；后端写好）。
 */
said: string, 
/**
 * 那台上的各处：全局一行在前（没有也列），再是每个装着它的项目。
 */
places: Array<ExtPlace>, bring: ExtBring | null, 
/**
 * 没有「装到…」时为什么（现状 ＋ 能做什么）。
 */
note: string | null, };
type ExtDetail = { label: string, value: string, };
type ExtDone = { path: string, 
/**
 * 写了 / 删了的那几个。
 */
changed: Array<string>, 
/**
 * 做成了，但有一件要知道的（执行位没改成 · 没记下来 · 空目录没收掉 …）。
 */
note: string | null, };
type ExtKind = "skill" | "mcp" | "plugin";
type ExtKnown = { 
/**
 * 名字底下那一句：从哪来（cc-monitor 自带 · 发布处）。
 */
from: string, 
/**
 * 内置备注（有才有）。
 */
note: string | null, 
/**
 * 装上之后要在那台的 agent 配置里加钩子：抽屉里每台一行钩子状态（问那台的 `hooks-diag`）。
 */
hooks: boolean, };
type ExtLegend = { state: ExtState, said: string, };
type ExtList = { machines: Array<ExtMachine>, rows: Array<ExtRow>, problems: Array<string>, 
/**
 * 表下图例：列哪几态 ＋ 各一句（「关着」只在有一台装着插件时列）。
 */
legend: Array<ExtLegend>, 
/**
 * 表顶「认得」那一组的组头（带 `known` 的那几行排在最前，界面在它们前面放这一句）。
 */
knownTitle: string, };
type ExtListReq = { 
/**
 * `true` = 这一问算「来看了一次」（扩展页每次变可见时的第一问）—— 「新见到」按上一次来看算。缺 · `null` ⇒ 不算。
 */
visit?: boolean, };
type ExtLoc = { "level": "user" } | { "level": "project", dir: string, };
type ExtMachine = { 
/**
 * 枢纽认它的键：本机后端自己 = `null`；别的台 = 可达表里的名字；没连上 = `null` 且 `reachable = false`。
 */
key: string | null, 
/**
 * 就是本机后端这一台。
 */
here: boolean, reachable: boolean, 
/**
 * 给人看的名字（本机 ⇒ `copy_core::machine_word`；别的台 ⇒ 可达表里的名字，没有就是那台自报的称呼）。
 */
name: string, 
/**
 * 那台的 MCP 列表（那台 `mcp-read` 的成品原样：本机后端问到再交，`faces/assets/ext_list_face.rs::with_mcp`）；
 * 表里没有 MCP 行 · 那台没连上 · 问不到 ⇒ 缺（界面那台的 MCP 格不画小标）。这一层只转交，只读每条的家 · 名字 · 不一致 · 那一句
 * 来拆同名不一致的行（[`split_mismatch`]）；形状是 `mcp-read` 的回包（金样 `tests/__fixtures__/mcp-read.golden.json` 钉），界面按那个生成类型收（`ext-reads.ts::mcpOf`）。
 */
mcp?: unknown, 
/**
 * 没连上的那一台：那一句（那台名 ＋ 这一列那一份记下的时刻，照看的那台的时区写好），界面照抄；连着 · 本机 ⇒ 缺。
 */
offlineSaid?: string, };
type ExtPlace = { at: ExtLoc, 
/**
 * 全局那一行：`same` · `differs` · `missing`；项目那几行：`same` · `differs`（与「这一版」比）。
 */
state: ExtState, 
/**
 * 这一处那一句（后端写好）。
 */
said: string, 
/**
 * skill：那一处的目录（「在文件窗口里打开」用）。
 */
dir: string | null, 
/**
 * 这一处有「卸载」。
 */
uninstall: boolean, 
/**
 * 有它、却没有「卸载」时为什么。
 */
note: string | null, 
/**
 * 这一处自己的一句（插件：版本 · 开着 / 关着 · 出处）；别的种类没有。
 */
line?: string, };
type ExtRow = { 
/**
 * 哪一家的（线上的 kind）；默认那一家 ⇒ 缺（同只有一家时那一形）。卸 · 装那一跳照它问回那一家。
 */
agent?: AgentKind, 
/**
 * 那一家对人的叫法（后端写好）：表里不止一家时每行都给，只一家 ⇒ 缺（线上形同只有一家时）。
 */
agentSaid?: string, kind: ExtKind, 
/**
 * 种类那一格的字（后端写好）。
 */
kindSaid: string, name: string, about: string | null, detail: Array<ExtDetail>, new: boolean, 
/**
 * cc-monitor 认得的那几样才有（表顶一组，排在最前）。
 */
known: ExtKnown | null, 
/**
 * 用户写的备注（随目录在后端之间同步）。
 */
note: string | null, cells: Array<ExtCell>, 
/**
 * MCP 同名、各号配置不一致、拆成几行的：这是拆出的第几行（从 0 数）；没拆 ⇒ 缺。
 */
variant?: number, 
/**
 * 拆出的那一行在各台挑哪一条（与 [`ExtList::machines`] 同序：那台 `mcp` 里 `entries` 的下标；那台没有这一份 ⇒ 空）；没拆 ⇒ 缺。
 */
picks?: Array<number | null>, 
/**
 * 拆成的那一行名字后面那一句（说不一致的那一条写好的 `held.said`）；没拆 ⇒ 缺。
 */
heldSaid?: string, 
/**
 * 插件那一行从哪来（同一光名字几个来源各是一行；条目上有那一家的写法就带 `key`，经不经插件命令管另由各格判；
 * 没写法的（旧对端）自成一行、不带 `key`，那一句照实说来源不明）；别的种类 · 自己发版的 ⇒ 缺。
 * 卸 · 装那一跳把 `key` 原样交回（没有就不交），后端照它找那一条。
 */
source?: ExtSource, };
type ExtScope = { from: ExtLoc, to: ExtLoc, };
type ExtSlot = { 
/**
 * `env` 或 `headers`。
 */
field: string, key: string, 
/**
 * 目标机那一条里已有这个键的值（可以沿用；不填就沿用）。
 */
kept: boolean, };
type ExtSource = { key?: string, said: string, };
type ExtState = "same" | "differs" | "missing" | "project" | "off";
type ExtTarget = { at: ExtLoc, ok: boolean, note: string | null, };
type ExtTokens = { source: string, target: string | null, };
type OwnSet = { names: Array<string>, digest: string, };
type SkillSourceFile = { path: string, 
/**
 * `null` = 装不过去的那一个。
 */
text: string | null, exec: boolean, };
type SkillTargetFile = { path: string, text: string, };
```
