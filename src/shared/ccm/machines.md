<!-- 生成物，勿手改：由 tests/backend/protocol_doc_gen.rs 从代码生成。重新生成：在 src/backend 下运行 cargo test --lib -- protocol_doc_gen，再运行 bash tests/scripts/bless-golden.sh 拷回 -->

# machines：命令参考

功能 `machines` 登记的 44 条入方向命令，各字段由代码生成。

## 目录

- `ccm-print`：一条别名实际会执行什么
- `ccm-probe`：本机的 `ccm` 支持哪些命令、在终端中运行它时实际调用的路径
- `ccm-user-path`：`ccm` 所在目录是否在用户级 `PATH` 中 · 添加 · 移除
- `deploy-install`：在目标机器上安装 / 升级后端
- `deploy-uninstall`：卸载目标机器的后端
- `machine-read`：机器表里每台此刻的状态
- `machine-find`：打的字是不是恰好一台（名字 · 本机 · ssh 配置的 Host · 名字后跟第几条）
- `machine-menu`：目标机器当前可执行的操作（打开终端 · 新建会话 · 文件 · 机器状态 · 加入机器表）
- `machine-wake`：唤醒目标机器的长连接（解除暂停，断开时立即重连）
- `machine-stop`：先停止目标机器的长连接，再停止目标机器的后台服务
- `place-verdict`：是否放置本机的二进制
- `pubkey-push`：把本机公钥写入目标机器的 `authorized_keys`
- `authorized-keys-add`：把一行公钥合并进本机的 `authorized_keys`
- `ccm-skill-state`：安装整套 ccm skill 到本机前的预览
- `ccm-skill-install`：把本机二进制自带的整套 ccm skill 安装到本机
- `exit-policy-read`：读取「退出行为」的值（该值保存在后端所在的机器上）
- `exit-policy-set`：写「退出行为」那个值，写完读回
- `prefs-read`：读取本机的偏好设置
- `prefs-set`：修改本机的偏好设置，写入后读回
- `features-set`：修改本机关闭的插件（内核插件 · 正被依赖的插件拒绝关闭），重启后生效
- `features-matrix`：各机器 × 各插件：开启 · 关闭 · 缺少什么 · 被谁依赖
- `plugins-add`：把一个独立程序加入本机的插件列表（查询一次它的插件清单；路径或名称冲突时拒绝）
- `plugins-remove`：从本机的插件列表中删除一项
- `status-line-preview`：按本机当前的托管终端预览一条状态行模板
- `machines-read`：读取本端的机器表
- `machines-try`：这组补丁若现在写入磁盘，机器表校验能否通过（不修改磁盘）
- `machines-set`：修改机器表（按键识别目标机器），写入后读回并推送 `changed {machines}`
- `host-keys-forget`：忘掉一台记下的主机指纹，读回机器表、推 `changed {machines}`
- `drift-report`：本机后端的偏差记录
- `diagnostics-report`：日志页的诊断信息整段
- `forward-start`：起一条本地端口转发
- `remote-probe`：测试连接
- `forward-stop`：停一条转发
- `forward-list`：列转发
- `backend-log`：本机后端 stderr 诊断文件的末尾部分
- `ssh-config-import`：批量导入预览
- `data-report`：「文件与数据」的视图数据
- `first-run`：首次运行「开始用」三步各自打没打勾
- `last-seen-read`：读取离线机器上次的值
- `last-seen-write`：记录一台机器本次读取成功的结果（或清除该机器的记录）
- `chores-mark`：记下「待办」里的一个选择
- `chores-merge`：向各机器查询「文件与数据」，合并文件计数
- `agent-home-check`：那个目录能不能当 agent 家目录
- `own-io`：本机后端自身文件的写入量

## 命令

请求与响应的信封、CLI 的调用方式与协议级错误码见同目录 [SKILL.md](SKILL.md) 的「信封与协议级码」一节。每条命令下方是其请求参数与响应由 Rust 生成的 TS 声明（连同引用到的类型）；多条命令共用的类型只在文末「共用类型」中出现一次。

#### `ccm-print`

一条别名实际会执行什么。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 仅在流上可用 · 写入语义：只读（幂等，可安全重试）

请求参数 `CcmPrintReq` · 响应 `CcmLine`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type CcmLine = { line: string, };
type CcmPrintReq = { 
/**
 * 最多 64 个、每个最长 4096 字节。
 */
args: Array<string>, };
```

错误码：`bad_args` · `refused`

#### `ccm-probe`

本机的 `ccm` 支持哪些命令、在终端中运行它时实际调用的路径。

不接受 `args` · 可取消 · 仅在流上可用 · 写入语义：只读（幂等，可安全重试）

请求参数 `NoArgs` · 响应 `CcmCard`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type CcmCard = { 
/**
 * CLI 契约版本（`CCM_VERSION`）。
 */
version: string, 
/**
 * 认得的 agent 种类。
 */
agents: Array<string>, 
/**
 * 这一份的 `BUILD_ID`。
 */
build: string, 
/**
 * 终端里敲 `ccm` 走到的是不是这一份，与那一句。
 */
onPath: OnPath, };
type OnPath = { verdict: OnPathVerdict, said: string, };
type OnPathVerdict = "ours" | "other" | "absent" | "unknown";
```

用到的共用类型（见文末「共用类型」）：`NoArgs`

错误码：`bad_args`

#### `ccm-user-path`

`ccm` 所在目录是否在用户级 `PATH` 中 · 添加 · 移除。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --ccm-user-path` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `UserPathReq` · 响应 `UserPath`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type UserPath = { state: UserPathState, said: string, 
/**
 * 问不出 / 改没成时的复制详情（原话在里面）；顺利 ⇒ `null`。
 */
detail: string | null, 
/**
 * 在 ⇒ 撤那一段；不在 ⇒ 加那一段；判不了 ⇒ `null`。
 */
command: string | null, };
type UserPathOp = "read" | "add" | "remove";
type UserPathReq = { op: UserPathOp, };
type UserPathState = "on" | "off" | "unknown" | "not_windows";
```

错误码：`bad_args`

#### `deploy-install`

在目标机器上安装 / 升级后端。

接受 `args` · 可取消 · 仅在流上可用 · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `DeployInstallReq` · 响应 `Installed`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type DeployInstallReq = { 
/**
 * 目标机器名（非空；用于查询机器表，状态视图数据也按它记录）。
 */
machine: string, };
type Installed = { said: string, };
```

错误码：`bad_args` · `io_failed` · `refused` · `unreachable` · `undecidable` · `not_carried` · `fenced` · `place_failed`

#### `deploy-uninstall`

卸载目标机器的后端。

接受 `args` · 可取消 · 仅在流上可用 · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `DeployUninstallReq` · 响应 `Uninstalled`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type DeployUninstallReq = { machine: string, };
type Uninstalled = { said: string, };
```

错误码：`bad_args` · `io_failed` · `refused` · `unreachable` · `not_carried` · `fenced` · `place_failed`

#### `machine-read`

机器表里每台此刻的状态。

不接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 仅在流上可用 · 写入语义：只读（幂等，可安全重试）

请求参数 `MachineReadReq` · 响应 `MachineRead`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type FleetLines = { 
/**
 * 首屏大字文案（「无会话」· 「本机无会话」· 尚无机器上报完成时的文案）。
 */
line: string, 
/**
 * 首屏下方的说明行（如何创建会话 · 哪些机器仍在连接 · 哪些机器未计入）。
 */
hint: string, 
/**
 * 机器列表页头文案（机器 N · 离线 a · 要更新 b；没有离线或需要更新的机器时不显示对应部分）。
 */
count: string, 
/**
 * 所有机器都已上报运行中会话列表（「连接此机器」关闭的不计入；未连接 · 已连接但未上报完成 ⇒ 假）。主窗口判断「所有机器都已上报」以它为准。
 */
allListed: boolean, };
type MachineRead = { machines: { [key in string]: MachineState }, empty: FleetLines, };
type MachineReadReq = Record<symbol, never>;
```

用到的共用类型（见文末「共用类型」）：`DialWhy` · `MachineDot` · `MachineFix` · `MachineFixButton` · `MachineStage` · `MachineState` · `MachineStateKind` · `MachineStripLine` · `Tone`

错误码：`bad_args`

#### `machine-find`

打的字是不是恰好一台（名字 · 本机 · ssh 配置的 Host · 名字后跟第几条）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --machine-find` · 写入语义：只读（幂等，可安全重试）

请求参数 `MachineFindReq` · 响应 `MachineFind`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type MachineFind = { hit: MachineHit | null, };
type MachineFindReq = { query: string, };
type MachineHit = { 
/**
 * 那台的名字（本机 ⇒ `<local>`；机器表里的写法）。
 */
machine: Machine, from: MachineFrom, 
/**
 * 名字后跟的数字：那台的第几条会话（从 1 起）；没跟 ⇒ 空。
 */
nth: number | null, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `MachineFrom`

错误码：`bad_args`

#### `machine-menu`

目标机器当前可执行的操作（打开终端 · 新建会话 · 文件 · 机器状态 · 加入机器表）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 仅在流上可用 · 写入语义：只读（幂等，可安全重试）

请求参数 `MachineMenuReq` · 响应 `MachineMenu`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type MachineMenu = { from: MachineFrom, 
/**
 * 那台的机器状态成品（同设置 › 机器卡那一份）；只在 ssh 配置里的那一种没有。
 */
head: MachineState | null, actions: Array<MenuAction>, };
type MachineMenuReq = { machine: Machine, };
type MenuAct = "open_terminal" | "new_session" | "files" | "machine_status" | "add_machine";
type MenuAction = { act: MenuAct, sub: string | null, blocked: string | null, note: string | null, };
```

用到的共用类型（见文末「共用类型」）：`DialWhy` · `Machine` · `MachineDot` · `MachineFix` · `MachineFixButton` · `MachineFrom` · `MachineStage` · `MachineState` · `MachineStateKind` · `MachineStripLine` · `Tone`

错误码：`bad_args` · `no_such_machine`

#### `machine-wake`

唤醒目标机器的长连接（解除暂停，断开时立即重连）。

接受 `args` · 可取消 · 仅在流上可用 · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `MachineWakeReq` · 响应 `MachineState`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type MachineWakeReq = { machine: string, };
```

用到的共用类型（见文末「共用类型」）：`DialWhy` · `MachineDot` · `MachineFix` · `MachineFixButton` · `MachineStage` · `MachineState` · `MachineStateKind` · `MachineStripLine` · `Tone`

错误码：`bad_args` · `unknown_machine` · `disabled` · `busy`

失败时带 `data` 的错误码：`busy` ⇒ `MachineState`

#### `machine-stop`

先停止目标机器的长连接，再停止目标机器的后台服务。

接受 `args` · 可取消 · 仅在流上可用 · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `MachineStopReq` · 响应 `MachineStopped`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type MachineStopReq = { machine: string, };
type MachineStopped = { stopped: string, pid: number | null, 
/**
 * 「停止」的结果文本（`--resident-stop` 输出行中该机器生成的文本，原样保留）。
 */
said: string, };
```

错误码：`bad_args` · `unknown_machine` · `stop_failed`

#### `place-verdict`

是否放置本机的二进制。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --place-verdict` · 写入语义：只读（幂等，可安全重试）

请求参数 `PlaceReq` · 响应 `PlaceAnswer`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type PlaceAnswer = { 
/**
 * `place`（放 / 换上去）· `keep`（盘上那一份不比这一份旧 ⇒ 不动、用它）。
 */
action: "place" | "keep", 
/**
 * 人读原因（`keep` 时点名两边各是哪一版）。
 */
why: string, };
type PlaceReq = { 
/**
 * 不在 ⇒ 没装 ⇒ 放；读不了 ⇒ `undecidable`，不当成没装。
 */
dest: string, machine: string, };
```

错误码：`bad_args` · `refused` · `undecidable`

#### `pubkey-push`

把本机公钥写入目标机器的 `authorized_keys`。

接受 `args` · 可取消 · CLI：`ccm -- --pubkey-push` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `PubkeyPushReq` · 响应 `PubkeyPushed`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type PubkeyPushReq = { 
/**
 * 设置页表单里那台（问的是机器表里同名那一台）。
 */
machine: Host, 
/**
 * 本机那份 `.pub` 的路径；缺 / 空 ⇒ 私钥同名 `.pub`（两样都没有 ⇒ `refused`，界面让人挑文件）。
 */
pubKeyPath?: string | null, };
type PubkeyPushed = { 
/**
 * 屏上那一句：加上了 · 本来就有，都带推的是哪一份（[`pushed_said`]）；界面照摆。
 */
said: string, };
```

用到的共用类型（见文末「共用类型」）：`Host`

错误码：`bad_args` · `bad_jump` · `refused` · `failed` · `offline` · `unsure`

#### `authorized-keys-add`

把一行公钥合并进本机的 `authorized_keys`。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --authorized-keys-add` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `KeyAddReq` · 响应 `KeyAdded`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type KeyAddReq = { key: string, };
type KeyAdded = { 
/**
 * 加上了 · 本来就有：本机后端照它配带路径的那一句（[`pushed_said`]）。
 */
outcome: PushOutcome, 
/**
 * 屏上那一句（不带路径，[`added_said`]）：手机照摆。
 */
said: string, };
type PushOutcome = "added" | "already";
```

错误码：`bad_args` · `refused` · `io_failed`

#### `ccm-skill-state`

安装整套 ccm skill 到本机前的预览。

不接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --ccm-skill-state` · 写入语义：只读（幂等，可安全重试）

请求参数 `NoArgs` · 响应 `CcmSkillState`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type CcmSkillState = { 
/**
 * 落点（`<skills 根>`，每份装成它底下以那一份名字为名的目录）。
 */
dest: string, 
/**
 * 内容会变的那几个（`<名>/<相对路径>`，缺的 ＋ 不一样的）；空 ⇒ 已是这一版。
 */
writes: Array<string>, 
/**
 * 要写、落点上已经有东西的那几份（装时先整个改名留作备份）。
 */
existing: Array<string>, 
/**
 * 内嵌那一套折出来的摘要。
 */
version: string, 
/**
 * 根底下还在的手拷旧名（绝对路径）：不是 cc-monitor 放的，需手动删。
 */
retired: Array<string>, };
```

用到的共用类型（见文末「共用类型」）：`NoArgs`

错误码：`bad_args` · `refused`

#### `ccm-skill-install`

把本机二进制自带的整套 ccm skill 安装到本机。

不接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --ccm-skill-install` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `NoArgs` · 响应 `CcmSkillInstalled`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type CcmSkillInstalled = { dest: string, 
/**
 * 写了的那几个（`<名>/<相对路径>`；全一致 ⇒ 空）。
 */
written: Array<string>, 
/**
 * 覆盖前整个改名成的那几份目录（之前没装过 · 一致 ⇒ 空）。
 */
backups: Array<string>, 
/**
 * 装完根底下还在的手拷旧名（原样没动）。
 */
retired: Array<string>, recordFailed: string | null, };
```

用到的共用类型（见文末「共用类型」）：`NoArgs`

错误码：`bad_args` · `bad_file` · `refused`

#### `exit-policy-read`

读取「退出行为」的值（该值保存在后端所在的机器上）。

不接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --exit-policy-read` · 写入语义：只读（幂等，可安全重试）

请求参数 `ExitPolicyReadReq` · 响应 `ExitPolicy`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type ExitPolicyReadReq = Record<symbol, never>;
```

用到的共用类型（见文末「共用类型」）：`ExitPolicy` · `FileState`

错误码：`bad_args`

#### `exit-policy-set`

写「退出行为」那个值，写完读回。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --exit-policy-set` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `ExitPolicySetReq` · 响应 `ExitPolicy`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type ExitPolicySetReq = { killOnExit: boolean, };
```

用到的共用类型（见文末「共用类型」）：`ExitPolicy` · `FileState`

错误码：`bad_args` · `io_failed`

#### `prefs-read`

读取本机的偏好设置。

不接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --prefs-read` · 写入语义：只读（幂等，可安全重试）

请求参数 `NoArgs` · 响应 `PrefsReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

用到的共用类型（见文末「共用类型」）：`FileState` · `NoArgs` · `Prefs` · `PrefsReply` · `ResumeWhere` · `Tab`

错误码：`bad_args`

#### `prefs-set`

修改本机的偏好设置，写入后读回。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --prefs-set` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `PrefsSet` · 响应 `PrefsReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type PrefsSet = { 
/**
 * 某一家的启动命令：`{kind: 命令}`，空串 ⇒ 删掉那一家（回到它的默认）。只动点到的那几家。
 */
launchers?: { [key in string]: string }, 
/**
 * 恢复时放在哪（三选）。
 */
resumeWhere?: ResumeWhere, 
/**
 * 某几个号的模型：`{号: 模型 | null}`，`null` ⇒ 删掉那一条。只动点到的那几个号。
 */
models?: { [key in string]: string | null }, 
/**
 * 某几家新会话的权限档：`{kind: 档 | null}`，`null` ⇒ 删掉那一条。写的时候核在那一家的清单里。
 */
permissionModes?: { [key in string]: string | null }, 
/**
 * 整张上限表（整张换掉）。
 */
contextLimits?: { [key in string]: number }, 
/**
 * 某一家的数据目录：`{kind: 路径}`，空串 ⇒ 删掉那一家（回到它自己的解析）。只动点到的那几家；改了要重启后端才生效。
 */
agentHomes?: { [key in string]: string }, 
/**
 * 子会话进不进标签页。
 */
childTab?: Tab, 
/**
 * 分身会话进不进标签页。
 */
bgTab?: Tab, 
/**
 * pb 的插件根目录：空串 ⇒ 删掉（回到认装着的插件）。
 */
pbDir?: string, 
/**
 * 计划页手加的目录（整节换掉；空表 ⇒ 一个都不加）。
 */
planDirs?: Array<string>, 
/**
 * 状态行模板：`null` ⇒ 回到随包的缺省；字串 ⇒ 照存（空串 ⇒ 不留那一行；认不出的键照存）。没给 ⇒ 不动。
 */
statusLine?: string | null, };
```

用到的共用类型（见文末「共用类型」）：`FileState` · `Prefs` · `PrefsReply` · `ResumeWhere` · `Tab`

错误码：`bad_args` · `unreadable` · `io_failed`

#### `features-set`

修改本机关闭的插件（内核插件 · 正被依赖的插件拒绝关闭），重启后生效。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --features-set` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `FeaturesSet` · 响应 `FeaturesSetReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type FeaturesSet = { off: Array<string>, };
type FeaturesSetReply = { said: string, };
```

错误码：`bad_args` · `refused` · `io_failed`

#### `features-matrix`

各机器 × 各插件：开启 · 关闭 · 缺少什么 · 被谁依赖。

不接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --features-matrix` · 写入语义：只读（幂等，可安全重试）

请求参数 `NoArgs` · 响应 `FeaturesMatrixReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type FeatureCell = { name: string, tier: Tier, 
/**
 * `features.json` 中是否启用（由该机器上报；未上报 ⇒ 与运行中的状态一致：不是 `off` 即视为启用）。
 */
next: boolean, said: string, 
/**
 * 显示名：该机器上报的 `title`，未上报 ⇒ 登记名。两端直接显示，不按名字查表。
 */
title: string, } & ({ "state": "on" } | { "state": "off" } | { "state": "gap", code: string, });
type FeatureColumn = { 
/**
 * 机器名（本机为「本机」一词）。
 */
machine: string, said?: string, cells: Array<FeatureCell>, };
type FeaturesMatrixReply = { columns: Array<FeatureColumn>, };
type Tier = "core" | "optional";
```

用到的共用类型（见文末「共用类型」）：`NoArgs`

错误码：`bad_args` · `refused`

#### `plugins-add`

把一个独立程序加入本机的插件列表（查询一次它的插件清单；路径或名称冲突时拒绝）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --plugins-add` · 写入语义：动作（不自动重试）

请求参数 `PluginsAddReq` · 响应 `PluginList`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type PluginsAddReq = { path: string, };
```

用到的共用类型（见文末「共用类型」）：`PluginList` · `PluginRow`

错误码：`bad_args` · `refused` · `io_failed`

#### `plugins-remove`

从本机的插件列表中删除一项。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --plugins-remove` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `PluginsRemoveReq` · 响应 `PluginList`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type PluginsRemoveReq = { name: string, };
```

用到的共用类型（见文末「共用类型」）：`PluginList` · `PluginRow`

错误码：`bad_args` · `refused` · `io_failed`

#### `status-line-preview`

按本机当前的托管终端预览一条状态行模板。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --status-line-preview` · 写入语义：只读（幂等，可安全重试）

请求参数 `StatusLinePreviewReq` · 响应 `StatusLinePreview`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type StatusField = { 
/**
 * 模板里写的样子（`{name}`）。
 */
key: string, 
/**
 * 说明那一句。
 */
says: string, };
type StatusLinePreview = { 
/**
 * 照 [`PREVIEW_COLS`] 列写好的那一行（左段靠左、右段靠右）；模板空 ⇒ 不留那一行，`null`。
 */
line: string | null, 
/**
 * 有认不出的键 ⇒ 写好的那一句；没有 ⇒ `null`。
 */
unknownSaid: string | null, fields: Array<StatusField>, defaultTemplate: string, 
/**
 * 照哪一个算的（照哪个托管终端 · 没有活着的 ⇒ 照示例值 · 模板空 ⇒ 不留那一行）。
 */
from: string, };
type StatusLinePreviewReq = { template?: string | null, };
```

错误码：`bad_args`

#### `machines-read`

读取本端的机器表。

不接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --machines-read` · 写入语义：只读（幂等，可安全重试）

请求参数 `NoArgs` · 响应 `MachinesReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

用到的共用类型（见文末「共用类型」）：`FileState` · `Host` · `MachineRow` · `MachinesReply` · `NoArgs`

错误码：`bad_args`

#### `machines-try`

这组补丁若现在写入磁盘，机器表校验能否通过（不修改磁盘）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --machines-try` · 写入语义：只读（幂等，可安全重试）

请求参数 `MachinesEdits` · 响应 `MachinesTried`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type MachinesTried = { 
/**
 * 这串补丁若现在落盘，机器表那一道没过的那一处；过 ⇒ `null`（补丁本身认不出那一台 · 不成形 ⇒ 也是 `null`，留给写口去拒）。
 */
fault: MachineFault | null, };
```

用到的共用类型（见文末「共用类型」）：`ElemKey` · `MachineEdit` · `MachineFault` · `MachineFaultCode` · `MachinesEdits`

错误码：`bad_args`

#### `machines-set`

修改机器表（按键识别目标机器），写入后读回并推送 `changed {machines}`。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 仅在流上可用 · 写入语义：条件写入（请求参数 `edits` 携带从所属机器读到的版本标识，不一致时返回 `stale` 等错误码）

请求参数 `MachinesEdits` · 响应 `MachinesSet`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type MachinesSet = { machines: MachinesReply, };
```

用到的共用类型（见文末「共用类型」）：`ElemKey` · `FileState` · `Host` · `MachineEdit` · `MachineFault` · `MachineFaultCode` · `MachineRow` · `MachinesEdits` · `MachinesReply`

错误码：`bad_args` · `unreadable` · `element_gone` · `element_exists` · `bad_machine` · `io_failed`

失败时带 `data` 的错误码：`bad_machine` ⇒ `MachineFault`

#### `host-keys-forget`

忘掉一台记下的主机指纹，读回机器表、推 `changed {machines}`。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 仅在流上可用 · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `HostKeysForgetReq` · 响应 `MachinesReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type HostKeysForgetReq = { machine: Machine, };
```

用到的共用类型（见文末「共用类型」）：`FileState` · `Host` · `Machine` · `MachineRow` · `MachinesReply`

错误码：`bad_args` · `unreadable` · `element_gone` · `io_failed`

#### `drift-report`

本机后端的偏差记录。

不接受 `args` · 可取消 · CLI：`ccm -- --drift-report` · 写入语义：只读（幂等，可安全重试）

请求参数 `NoArgs` · 响应 `DriftReport`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type DriftEntry = { 
/**
 * 看不懂的那个值（记录 type / kind / status / token）。
 */
key: string, 
/**
 * 见过多少次（本进程内的计数，不落盘）。
 */
count: number, };
type DriftFaceReport = { 
/**
 * 那一家的面的名字（那一家自己的词）。
 */
face: string, 
/**
 * 按 `count` 降序、同数按键名升序（键数触顶后新键并进溢出键 [`OVERFLOW_KEY`]）。
 */
entries: Array<DriftEntry>, };
type DriftReport = { faces: Array<DriftFaceReport>, 
/**
 * 机器页那一格（「会话流 ×n · 已记入诊断信息 · 不影响显示」，n ＝ 各面加起来几个键；一个都没有 ⇒「无」），出口照抄。
 */
said: string, };
```

用到的共用类型（见文末「共用类型」）：`NoArgs`

错误码：`bad_args`

#### `diagnostics-report`

日志页的诊断信息整段。

接受 `args` · 可取消 · CLI：`ccm -- --diagnostics-report` · 写入语义：只读（幂等，可安全重试）

请求参数 `DiagnosticsReportReq` · 响应 `DiagnosticsReport`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type DiagnosticsReport = { 
/**
 * 整段可复制的诊断文本。
 */
text: string, 
/**
 * 日志页「未识别数据」一行的完整文本（无法读取的机器 · 有未识别数据的机器 · config.json 中的项数；都没有 ⇒ 无）：界面原样显示，不另行计数。
 */
unknownSaid: string, 
/**
 * config.json 中无法识别的顶层键（按文件中的顺序；已识别的不包含在内）：设置窗口顶部的提示条按它显示键名，界面不另行计算或计数。
 */
configUnknownKeys: Array<string>, };
type DiagnosticsReportReq = { 
/**
 * monitor 当前版本号。
 */
version: string, 
/**
 * 当天的日志文件（未写入文件 ⇒ 无）。
 */
logFile?: string, 
/**
 * `config.json` 原文的顶层键（按文件中的顺序；无法读取 ⇒ 空）。
 */
configKeys: Array<string>, };
```

错误码：`bad_args`

#### `forward-start`

起一条本地端口转发。

接受 `args` · 可取消 · 仅在流上可用 · 写入语义：动作（不自动重试）

请求参数 `ForwardStartReq` · 响应 `ForwardStarted`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type ForwardStartReq = { 
/**
 * 那台的名字。
 */
origin: Machine, 
/**
 * 绑本机 `127.0.0.1:localPort`：用户敲进去的原文，这里解（界面不判是不是端口）。
 */
localPort: string, 
/**
 * 每接进一条连接开一条到那台 `remoteHost:remotePort` 的 direct-tcpip。
 */
remoteHost: string, 
/**
 * 同 `localPort`：原文。
 */
remotePort: string, };
type ForwardStarted = { 
/**
 * `fwd-<n>`，本进程内单调。
 */
id: string, };
```

用到的共用类型（见文末「共用类型」）：`Machine`

错误码：`bad_args` · `bad_spec` · `unknown_machine` · `unreachable` · `bad_jump` · `full` · `failed`

#### `remote-probe`

测试连接。

接受 `args` · 在连接内直接完成 · 仅在流上可用 · 写入语义：只读（幂等，可安全重试）

请求参数 `ProbeReq` · 响应 `null`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type ProbeReq = { 
/**
 * 1..=64 个 `[A-Za-z0-9-]`；进度帧 `probe` 原样回填。
 */
ticket: string, 
/**
 * 那台的配置。
 */
machine: Host, 
/**
 * 人在确认卡上点了确认的那一枚指纹（上一趟结局的 `hostKeyUnknown`）：原样进这一趟的拨号请求（`confirmed_host_key`）；缺 ⇒ 没人确认。
 */
confirmed_host_key?: string, };
```

用到的共用类型（见文末「共用类型」）：`Host`

错误码：`bad_args` · `bad_jump` · `failed`

#### `forward-stop`

停一条转发。

接受 `args` · 可取消 · 仅在流上可用 · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `ForwardId` · 响应 `ForwardId`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type ForwardId = { 
/**
 * 转发号（`fwd-<n>`）。
 */
id: string, };
```

错误码：`bad_args` · `not_found`

#### `forward-list`

列转发。

不接受 `args` · 可取消 · 仅在流上可用 · 写入语义：只读（幂等，可安全重试）

请求参数 `NoArgs` · 响应 `Forwards`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type ForwardRow = { id: string, 
/**
 * 那台的名字。
 */
origin: Machine, localPort: number, remoteHost: string, remotePort: number, 
/**
 * `running`（链路还在）· `error`（链路自己收工了，留在账上等人停）。
 */
state: "running" | "error", 
/**
 * 列表里那一行给人看的字（那台 · 本机口 → 远端 · 连接数），界面照抄。
 */
said: string, };
type Forwards = { forwards: Array<ForwardRow>, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `NoArgs`

错误码：`bad_args`

#### `backend-log`

本机后端 stderr 诊断文件的末尾部分。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --backend-log` · 写入语义：只读（幂等，可安全重试）

请求参数 `BackendLogReq` · 响应 `LogTail`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type BackendLogReq = { 
/**
 * 只回尾部这么多字节；缺 ⇒ 封顶 256 KiB（给多了也照封顶）。
 */
maxBytes?: number, };
type LogTail = { 
/**
 * 本进程 stderr 此刻落在的那份文件；没装（stdio 载体 · 没被交路径）⇒ `null`。
 */
path: string | null, 
/**
 * 那份文件的总大小，写好的字（`copy_core::size_text`）；没装 ⇒ `null`。
 */
size_text: Words | null, 
/**
 * 尾部正文（lossy UTF-8）；截断时从截点后第一个换行起，不给半行。
 */
text: string, 
/**
 * 前面还有没回的字节。
 */
truncated: boolean, };
```

用到的共用类型（见文末「共用类型」）：`Words`

错误码：`bad_args` · `failed`

#### `ssh-config-import`

批量导入预览。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 总期限上限 28 秒（带 `within_ms` / `--within-ms` 时收紧为该值减 2 秒） · CLI：`ccm -- --ssh-config-import` · 写入语义：只读（幂等，可安全重试）

请求参数 `NoArgs` · 响应 `SshImported`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type SshImportGroup = { label: string, host: string, port: number, user: string, keyPath: string | null, 
/**
 * 组内除 `host` 外的其余地址（去重；端口与组首不同则 `host:port`）。单机组为空。
 */
addresses: Array<string>, 
/**
 * 组内首个非空 proxyjump（别名）。
 */
jump: string | null, members: Array<SshImportMember>, 
/**
 * 这一组已在机器表里（组里任一地址 ＋ 用户 ＋ 端口与表里某台的拨号地址相同；表是本机后端自己那一张）。
 */
inList: boolean, 
/**
 * 预览那一行给人看的说明：地址 · 用户（空 ⇒「无用户名」）· 经跳板 · 备用地址几个（[`words_of`] 写，界面照抄）。
 */
summary: string, 
/**
 * 拆开之后那一行：列各成员的别名。
 */
splitInto: string, 
/**
 * 「按地址拆成 ×N」那颗的字；成员只有一个 ⇒ 缺（不出那颗）。
 */
splitAction: string | null, };
type SshImportMember = { alias: string, host: string, port: number, proxyJump: string | null, };
type SshImported = { groups: Array<SshImportGroup>, 
/**
 * 有别名在期限内没读完（整批的期限用完 · 那一发卡住）：`groups` 只是读到的那一部分。
 */
partial: boolean, };
```

用到的共用类型（见文末「共用类型」）：`NoArgs`

错误码：`bad_args`

#### `data-report`

「文件与数据」的视图数据。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 接受 `view`（整个响应为 `data_report`） · CLI：`ccm -- --data-report` · 写入语义：只读（幂等，可安全重试）

请求参数 `FootprintReq` · 响应 `DataReport`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type FootprintReq = { client?: FootprintClient | null, };
```

用到的共用类型（见文末「共用类型」）：`ChangedAct` · `ChangedAsk` · `ChangedDo` · `ChangedFile` · `Chore` · `ChoreAction` · `ChoreCounts` · `ChoreKind` · `ChoreState` · `ChoreTag` · `ChoreTone` · `DataReport` · `FootprintClient` · `LineDiff` · `LineDiffKind` · `LineDiffRow` · `OwnClass` · `OwnItem` · `UndoAt` · `Words`

错误码：`bad_args` · `failed` · `ledger_unreadable`

#### `first-run`

首次运行「开始用」三步各自打没打勾。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --first-run` · 写入语义：只读（幂等，可安全重试）

请求参数 `FirstRunReq` · 响应 `FirstRun`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type FirstRun = { steps: Array<FirstRunStep>, 
/**
 * 「开始用」那一块点过「跳过」（`chores-mark` 的 `skipStart` 写）。
 */
skipped: boolean, };
type FirstRunAct = { label: Words, go: FirstRunGo, };
type FirstRunGo = "aliases" | "add_machine";
type FirstRunReq = Record<symbol, never>;
type FirstRunStep = { id: FirstRunStepId, done: boolean, name: Words, hint: Words, act: FirstRunAct, };
type FirstRunStepId = "terminal" | "remote";
```

用到的共用类型（见文末「共用类型」）：`Words`

错误码：`bad_args`

#### `last-seen-read`

读取离线机器上次的值。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --last-seen-read` · 写入语义：只读（幂等，可安全重试）

请求参数 `LastSeenReadReq` · 响应 `LastSeen`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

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
type AgentKind = string;
type AuthStyle = "bearer" | "x-api-key" | "none";
type Badge = { text: Words, warn: boolean, };
type InterruptRow = { label: string, items: Array<string>, };
type KeyModels = { main?: string, small?: string, subagent?: string, };
type LastSeen = { accounts: Seen<AccountsList> | null, data: Seen<DataReport> | null, };
type LastSeenReadReq = { 
/**
 * 哪台（机器名）。
 */
origin: Machine, };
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
type QuotaCell = { text: Words, tone: Tone, };
type RemoveAsk = { 
/**
 * 删除的是默认账号且有接替者 ⇒ 「之后新会话默认 X」；其他情况 ⇒ 缺省。
 */
body?: string, 
/**
 * 「删除」行 · 「保留」行。
 */
rows: Array<InterruptRow>, };
type Seen<T> = { "state": "kept", seen: SeenAt, value: T, } | { "state": "unreadable", seen: SeenAt, };
type SeenAt = { 
/**
 * 记录的时刻（毫秒）。
 */
atMs: number, 
/**
 * 「采样于 12:03」（后端按文案表与该机器的时钟生成）。
 */
said: Words, };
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
```

用到的共用类型（见文末「共用类型」）：`ChangedAct` · `ChangedAsk` · `ChangedDo` · `ChangedFile` · `Chore` · `ChoreAction` · `ChoreCounts` · `ChoreKind` · `ChoreState` · `ChoreTag` · `ChoreTone` · `DataReport` · `LineDiff` · `LineDiffKind` · `LineDiffRow` · `Machine` · `OwnClass` · `OwnItem` · `Tone` · `UndoAt` · `Words`

错误码：`bad_args` · `io_failed`

#### `last-seen-write`

记录一台机器本次读取成功的结果（或清除该机器的记录）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --last-seen-write` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `LastSeenWriteReq` · 响应 `LastSeenWritten`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type LastSeenWriteReq = { origin: Machine, kind?: SeenKind, 
/**
 * 那一份应答（对象，序列化后 ≤ 256 KiB）。
 */
value?: Record<string, unknown>, 
/**
 * `true` ⇒ 清掉这台的上次值（删机器时）。
 */
forget?: boolean, };
type LastSeenWritten = { 
/**
 * 记下的时刻（毫秒）。
 */
atMs: number, };
type SeenKind = "accounts" | "data";
```

用到的共用类型（见文末「共用类型」）：`Machine`

错误码：`bad_args` · `io_failed` · `too_large`

#### `chores-mark`

记下「待办」里的一个选择。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --chores-mark` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `ChoresMarkReq` · 响应 `ChoresMarks`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type ChoresMarkReq = { "op": "decline", id: string, } | { "op": "undecline", id: string, } | { "op": "selfPaste", rc: string, } | { "op": "unselfPaste", } | { "op": "skipStart", } | { "op": "unskipStart", };
type ChoresMarks = { 
/**
 * 点过「不用了」的那几件（件的 `id`）。
 */
declined: Array<string>, 
/**
 * 选了「我自己贴」的那份启动文件（绝对路径）；没选 ⇒ `None`。
 */
selfPaste: string | null, 
/**
 * 首次运行「开始用」那一块点过「跳过」（`footprint/readiness.rs` 读它）。
 */
startSkipped: boolean, };
```

错误码：`bad_args` · `io_failed` · `marks_unreadable`

#### `chores-merge`

向各机器查询「文件与数据」，合并文件计数。

接受 `args` · 可取消 · CLI：`ccm -- --chores-merge` · 写入语义：只读（幂等，可安全重试）

请求参数 `ChoresMergeReq` · 响应 `ChoresMerged`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type ChoresAt = { origin: Machine, report?: DataReport, said?: string, };
type ChoresMergeReq = { client?: FootprintClient | null, };
type ChoresMerged = { total: ChoreCounts, machines: Array<ChoresAt>, };
```

用到的共用类型（见文末「共用类型」）：`ChangedAct` · `ChangedAsk` · `ChangedDo` · `ChangedFile` · `Chore` · `ChoreAction` · `ChoreCounts` · `ChoreKind` · `ChoreState` · `ChoreTag` · `ChoreTone` · `DataReport` · `FootprintClient` · `LineDiff` · `LineDiffKind` · `LineDiffRow` · `Machine` · `OwnClass` · `OwnItem` · `UndoAt` · `Words`

错误码：`bad_args`

#### `agent-home-check`

那个目录能不能当 agent 家目录。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --agent-home-check` · 写入语义：只读（幂等，可安全重试）

请求参数 `AgentHomeCheckReq` · 响应 `AgentHomeCheck`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type AgentHomeCheck = { 
/**
 * 不能用 ⇒ 写好的那一句（不在 · 不是目录 · 没有会话记录，带用户交来的原样路径）；能用 ⇒ `null`。
 */
said: Words | null, };
type AgentHomeCheckReq = { 
/**
 * 要查的目录：绝对路径，或 `~` 打头（`~` · `~/…` · `~\…`，按这台家目录展开）。
 */
path: string, };
```

用到的共用类型（见文末「共用类型」）：`Words`

错误码：`bad_args`

#### `own-io`

本机后端自身文件的写入量。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 仅在流上可用 · 写入语义：只读（幂等，可安全重试）

请求参数 `NoArgs` · 响应 `OwnIo`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/machines/TypedCommands.ts`）：

```ts
type OwnIo = { rows: Array<OwnIoRow>, };
type OwnIoRow = { 
/**
 * 那一行的 `id`（同 `data-report` 的 `own[].id`）。
 */
id: string, 
/**
 * 写了多少（写好的字：次数 ＝ 整份写 ＋ 追加，大小 ＝ 两样字节相加）。
 */
wrote: Words, 
/**
 * 同一份字节按起点到此刻的分钟折算（写好的字）；没有数 ⇒ `acct.val.none`。
 */
rate: Words, };
```

用到的共用类型（见文末「共用类型」）：`NoArgs` · `Words`

错误码：`bad_args`

## 共用类型

```ts
type ChangedAct = { does: ChangedDo, 
/**
 * 按钮上的字。
 */
label: string, 
/**
 * 点了先问的那一句（标题 · 动作名 · 后果）；不问 ⇒ `null`。
 */
ask: ChangedAsk | null, };
type ChangedAsk = { title: string, action: string, body: string, };
type ChangedDo = "revert" | "forget" | "reveal";
type ChangedFile = { path: string, what: string, 
/**
 * 撤回在哪（设置窗的页 · 栏 · 锚点）；没有 ⇒ `null`。
 */
undo: UndoAt | null, 
/**
 * 这一行就地那几颗按钮（cc-monitor 改过的项目级 MCP 配置才有；字与确认框的字都写好，界面照抄、照 `does` 接线）。
 * 没有 ⇒ 线上不出这一格（足迹那几行的线上形不变）。
 */
acts?: Array<ChangedAct>, };
type Chore = { id: string, kind: ChoreKind, state: ChoreState, name: string, loc: string, said: string, why: string, steps: Array<string>, 
/**
 * 要贴的那几行的行差（与写类工具那一张卡同一形）；没有要贴进文件的（命令一类）⇒ 缺。
 */
diff: LineDiff | null, copy: string | null, whole: string | null, 
/**
 * 「整份」盖了哪几件（同一份文件里两件都没做 ⇒ 两件的 id）。
 */
wholeCovers: Array<string>, file: string | null, 
/**
 * 去哪一处做（设置窗的页 · 栏 · 锚点）。
 */
go: UndoAt | null, howUrl: string | null, action: ChoreAction, 
/**
 * 名字旁那枚小标签（类 · 态定了之后写好）。
 */
tag: ChoreTag, 
/**
 * 状态点的色。
 */
tone: ChoreTone, 
/**
 * 这台后端新认出它做成了（[`recognize`]：从没做 · 过期变成已做之后 [`RECOGNIZED_SECS`] 之内）：段头下那一句「已认出 …」照它列。
 * 没认出 ⇒ 不上线（缺 ＝ 假；旧版后端答的也没有这一格）。
 */
newlyDone?: boolean, };
type ChoreAction = "copyCommand" | "copySnippet" | "decide" | "locate" | "how" | "installFirst";
type ChoreCounts = { 
/**
 * 进角标的：要做 ＋ 待定 ＋ 要装，还没做完的（没做 · 过期）。
 */
badge: number, 
/**
 * 还没做完的：不是已做、也不是不用了。
 */
open: number, 
/**
 * 还没做完的要做（过期的本来就升成要做）。以下四类合起来就是 `open`。
 */
must: number, 
/**
 * 还没做完的待定。
 */
decide: number, 
/**
 * 还没做完的要装。
 */
install: number, 
/**
 * 还没做完的要装 · 可选与可选（含先决没满足的）。
 */
optional: number, 
/**
 * 已做。
 */
done: number, };
type ChoreKind = "must" | "decide" | "install" | "installOptional" | "optional";
type ChoreState = "todo" | "done" | "expired" | "blocked" | "declined";
type ChoreTag = { text: string, kind: ChoreKind, };
type ChoreTone = "ok" | "bad" | "warn" | "muted";
type DataReport = { changedFiles: Array<ChangedFile>, todo: Array<Chore>, 
/**
 * 这台有没有 tmux（查不动 ⇒ `null`）。
 */
tmux: boolean | null, 
/**
 * 「待办」各类的件数。
 */
counts: ChoreCounts, 
/**
 * 几台排先后的键，小的在前：有进角标的件 0 · 只剩别的没做完的 1 · 没事 2。
 */
rank: number, own: Array<OwnItem>, };
type DialWhy = "resolve" | "unreachable" | "timeout" | "host_key" | "host_key_unknown" | "auth" | "password" | "key_unreadable" | "jump" | "session_denied" | "other";
type ElemKey = { fields: Array<string>, equals: string, };
type ExitPolicy = { 
/**
 * 未设置 · 已选择 · 无法读取（同样正常响应，不算失败）：同一个文件的三种状态（[`crate::FileState`]）。
 */
state: FileState, 
/**
 * 生效值：monitor 退出时结束本机后端守护进程。
 */
killOnExit: boolean, 
/**
 * `unreadable` 时的原因（不含原始错误信息）。
 */
reason: string | null, 
/**
 * `unreadable` 时可复制的详情（时刻 · 机器 · 命令 · 错误码 · 原始错误信息；排列方式同失败响应）。
 */
detail: string | null, 
/**
 * 该文件的路径（位于 `~/.cc-monitor/` 下；无法确定家目录时为 `null`）。
 */
path: string | null, 
/**
 * 这个值含义的一句说明。
 */
said: string, };
type FileState = "absent" | "ok" | "unreadable";
type FootprintClient = { home: string, path?: string | null, webview?: string | null, };
type Host = { 
/**
 * 这台的名字（origin）；空 ⇒ 用 `host`。
 */
label: string, 
/**
 * 首选地址。
 */
host: string, 
/**
 * 端口（缺 ＝ 22；缺省只住这里，两端的表单空着就不交这一键）。
 */
port?: number, user: string, 
/**
 * 钥匙文件路径（这台上的；空 ＝ 照 ssh 的缺省找）。
 */
keyPath: string, 
/**
 * 备用地址（竞发）。
 */
addresses: Array<string>, 
/**
 * 跳板：另一台的名字（空 ＝ 直连）。
 */
jump: string, 
/**
 * 连不连这台。
 */
connect: boolean, };
type LineDiff = { rows: Array<LineDiffRow>, 
/**
 * 折叠时先显示的行数；`rows` 多于它时其余在展开后显示。
 */
shown: number, 
/**
 * 行未给全（超过字数上限，在段边界处停止）；`added` / `removed` 仍是整体的数量。
 */
truncated: boolean, 
/**
 * 整体新增几行 · 删除几行。
 */
added: number, removed: number, 
/**
 * 「+N −M」说明（与过程行右侧的说明在同一处写入）；没有增删时为空串。
 */
stat: string, 
/**
 * 降级说明：修改前后行数太多、未逐行比较，只显示整体删除 ＋ 整体新增（两端原样显示）；已逐行比较时省略。
 */
notice?: string, 
/**
 * 折叠时的「显示全部改动 +N −M」按钮：`rows` 多于 `shown` 时为写好的说明；全部能显示时省略（前端不显示该按钮）。
 */
showAllText?: string, };
type LineDiffKind = "add" | "del" | "ctx" | "head";
type LineDiffRow = { kind: LineDiffKind, 
/**
 * 行正文（不带行首标记；过长的行截断并以「…」结尾）。段头时为写好的文字。
 */
text: string, 
/**
 * 修改前 · 修改后的行号（从 1 起）：新增行没有修改前行号，删除行没有修改后行号；段头 · 根据参数计算的那一份（不知道在文件第几行）时省略。
 */
oldNo?: number, newNo?: number, };
type Machine = string;
type MachineDot = "up" | "pending" | "warn" | "failed" | "off";
type MachineEdit = { "op": "setin", where: Array<ElemKey>, field: string, value: unknown, } | { "op": "insertin", where: Array<ElemKey>, value: unknown, } | { "op": "removein", where: Array<ElemKey>, };
type MachineFault = { 
/**
 * `no_host` 地址为空 · `no_user` 用户为空 · `port` 端口不在 1–65535 · `name_taken` 与另一台机器同名 ·
 * `leading_dash` 地址 / 用户以 `-` 开头（打开终端时会被 ssh 当作选项）。
 */
code: MachineFaultCode, 
/**
 * 出问题的机器名称（`label` 非空时取它，否则取 `host`）。
 */
name: string, 
/**
 * 该字段下方的说明文本（添加机器对话框与机器卡片共同读取）。
 */
said: string, };
type MachineFaultCode = "no_host" | "no_user" | "port" | "name_taken" | "leading_dash";
type MachineFix = "retry" | "conn_settings" | "push_key" | "compare_fingerprint" | "update" | "connect" | "install" | "use_key";
type MachineFixButton = { fix: MachineFix, label: string, };
type MachineFrom = "local" | "table" | "ssh_config";
type MachineRow = { 
/**
 * 那台的名字（寻址用的那一个：`label`，空 ⇒ `host`，都去掉首尾空白）。
 */
name: string, 
/**
 * 那一台原样。
 */
host: Host, };
type MachineStage = "deploy" | "attach";
type MachineState = { 
/**
 * 该机器的显示名称（问题行文案中引用的就是它）。
 */
name: string, state: MachineStateKind, 
/**
 * 状态点的类别（两端都只按该字段选择状态点，不按 `state` 另行判断）。
 */
dot: MachineDot, 
/**
 * 该机器是否已连接（已连接 · 版本较旧 · 版本较新 ⇒ 是）：新建对话框能否选择它 · 设置中该行是否算作已连接 · 「机器已上线」均以该字段为准。
 */
linked: boolean, 
/**
 * 是否算作离线（页头「N 台离线」统计的就是该字段）：未连接 · 指纹不一致 · 不受支持 ⇒ 是；已登录、只是拒绝打开会话 ⇒ 否。
 */
offline: boolean, 
/**
 * 设置中该行是否查询该机器的账号摘要（已停用 · 尚无任何结果 ⇒ 不查询；其他状态都查询：已连接则查询该机器，未连接则查询一次获取上次的结果）。
 * 界面只按该字段决定是否查询，不按 `state` 另行判断。
 */
askSummary: boolean, 
/**
 * 连接失败的原因码（仅 `down` · `host_key_changed` 时有）。
 */
reason: DialWhy | null, 
/**
 * 正在连接时的当前步骤。
 */
stage: MachineStage | null, 
/**
 * 该机器上 cc-monitor 的产品版本号：与当前版本二进制相同时即为当前版本号；其他无法获取 ⇒ 空。
 */
version: string | null, 
/**
 * 该机器的操作系统（部署时查询过才有）。
 */
os: string | null, 
/**
 * 名称旁的状态词（已连接时为空）。
 */
word: string, 
/**
 * 问题行文案（空 ⇒ 不显示问题行）。
 */
said: string, 
/**
 * 机器离线文案（始终存在，由连接层生成；所有状态都携带）。出口需要显示机器离线时原样使用它，不各自取文案。
 */
offlineSaid: string, 
/**
 * 待发送消息已提交、未收到回执、本次请求已结束时显示的一行（始终存在，由连接方生成：「{name} 离线 · 连上后补交」；机器状态未知 ⇒ 状态未知文案）。
 * 两端输入框上方的提示栏原样显示，不拼接。
 */
heldSaid: string, 
/**
 * 待发送队列中的消息正在撤回、且该机器当前断开时显示的一行（始终存在，由连接方生成：「撤回中 · {name} 离线 · 连上后接着问」）：该消息不再提交，不借用 `held_said` 显示补交。
 * 两端输入框上方的提示栏原样显示，不拼接。
 */
withdrawHeld: string, 
/**
 * 编辑已发送的消息、其上一版本仍在撤回时，回退方式抽屉中显示的文案（始终存在，由连接方生成：「上一版正在撤回 · 等 {name} 答复」）：［回退并发送］禁用时原样显示。
 */
rewindHeld: string, fixes: Array<MachineFixButton>, 
/**
 * 指纹不一致时该机器本次出示的主机指纹（仅 `host_key_changed` 时有）。
 */
seenHostKey: string | null, 
/**
 * 指纹不一致时已知主机库中记录的指纹（仅 `host_key_changed` 时有；库中没有同类型的 ⇒ 空串）。由连接核心提供，不在此计算。
 */
expectedHostKey: string | null, 
/**
 * 复制详情：最近一次连接失败 / 不受支持时的详情（界面原样附在问题行文案之后）；已连接时末尾附加各连接的信息（在卡片标题的 ⋯ 菜单中复制）。
 */
detail: string | null, 
/**
 * 连接到该机器的路径说明（「经跳板 devbox · 经代理」；多跳时由外到内「经跳板 a → b」）：跳板取自配置，是否经代理在连接成功后才能确定。
 * 直连且不经代理 ⇒ 省略。界面存在时显示一行，不拼接文案；各连接的指标不显示在卡片标题上，而在 `detail` 末尾的「连接：」部分。
 */
route?: string, 
/**
 * 机器状态栏中的一行（缺失 ⇒ 不进入状态栏：已连接的 · 版本较新的 · 已停用的 · 状态未知的）。桌面与手机的状态栏都只按该字段显示。
 */
strip?: MachineStripLine, };
type MachineStateKind = "up" | "connecting" | "installing" | "updating" | "down" | "host_key_changed" | "needs_update" | "newer" | "disabled" | "unsupported" | "unknown";
type MachineStripLine = { tone: Tone, progress: boolean, };
type MachinesEdits = { edits: Array<MachineEdit>, };
type MachinesReply = { 
/**
 * 没有这份 · 读得懂 · 读不懂（读不懂也照答，不是失败）。
 */
state: FileState, 
/**
 * `unreadable` 时的原因（那一句不带原话）。
 */
reason: string | null, 
/**
 * `unreadable` 时的复制详情。
 */
detail: string | null, 
/**
 * 那份文件的路径（家目录说不出 ⇒ `null`）。
 */
path: string | null, 
/**
 * 照用的那一张：一台一行，带后端算好的名字（`{name, host}`；名字的算法只在拨号核心 `Host::name`，界面 · 壳都不再算）。
 */
hosts: Array<MachineRow>, 
/**
 * 每台记下的主机指纹（名字 → 指纹，库里没有的那台不出现；拨号核心那份库现读）。
 */
hostKeys: { [key in string]: Array<string> }, };
type NoArgs = Record<symbol, never>;
type OwnClass = "truth" | "cache";
type OwnItem = { 
/**
 * 闭集同 `relay_route_core::OWN_HOME_ENTRIES` ＋ `MONITOR_DATA_ENTRIES` ＋ `webview`。
 */
id: string, 
/**
 * 是什么（写好的那一句，界面照抄）。
 */
what: string, 
/**
 * 在家目录底下 ⇒ `~/…` 写法；不在（数据目录挪到别处 · 网页引擎目录）⇒ 绝对路径。
 */
path: string, 
/**
 * 显示名：`~/.cc-monitor/` 底下那一段（不在那底下 ⇒ 同 `path`），目录带尾 `/`。
 */
label: string, 
/**
 * 落点的绝对路径（分隔符照那台家目录的写法），打开 · 悬停照它。
 */
abs: string, dir: boolean, class: OwnClass, exists: boolean, 
/**
 * 不在盘上 ⇒ 写好的那一句（界面照抄）；在 ⇒ `null`。
 */
absent_said: Words | null, 
/**
 * 文件的大小，写好的字（`copy_core::size_text`）；目录 / 不在 ⇒ `null`。
 */
size_text: Words | null, };
type PluginList = { plugins: Array<PluginRow>, };
type PluginRow = { name: string, 
/**
 * 程序的绝对路径。
 */
path: string, };
type Prefs = { 
/**
 * 每一家（线上的 kind）用哪条启动命令（原值）；没有那一家 ⇒ 那一家自己的默认启动器。
 */
launchers: { [key in string]: string }, 
/**
 * 恢复会话不说放在哪时落在哪：托管 · tmux · 照那条会话起时那一种。
 */
resumeWhere: ResumeWhere, 
/**
 * 这台每个号默认用哪个模型（号 → 模型，原值）。
 */
models: { [key in string]: string }, 
/**
 * 从这台起新会话默认用哪个权限档（哪一家 → 那一家声明的档的原值）；恢复不读它。
 */
permissionModes: { [key in string]: string }, 
/**
 * 上下文上限表：模型名子串（大小写不敏感，最长匹配胜）→ 上限 tokens。
 */
contextLimits: { [key in string]: number }, 
/**
 * 每一家（线上的 kind）的数据目录（绝对路径）；没有那一家 ⇒ 照那一家自己的解析（环境变量 → 默认目录）。
 * 后端起来时读一次（`control::machine_prefs::apply_agent_homes`），改了要重启后端才生效。
 */
agentHomes: { [key in string]: string }, 
/**
 * planned-build 的插件根目录（绝对路径）；设了 ⇒ 计划那一族只认它，没设 ⇒ 认这台装着的插件。用的那一刻现读。
 */
pbDir: string | null, 
/**
 * 计划页手加的目录（绝对路径）：`plan-list` 与需手动的计划那一截除了活会话的工作目录，还问这几个。用的那一刻现读。
 */
planDirs: Array<string>, 
/**
 * 子会话（在会话里用 ccm 起的）进不进标签页；缺省隐藏。
 */
childTab: Tab, 
/**
 * 分身会话（那一家在后台起的主会话副本）进不进标签页；缺省显示。
 */
bgTab: Tab, 
/**
 * 托管终端的状态行模板：没设 ⇒ 随包的缺省（盘上不写这一格）；空串 ⇒ 不留那一行。照用的那一条只经
 * `host::managed::status::template_of` 取（缺省住字段表那一处）。瘦客户端接上时 · 偏好变了时现读。
 */
statusLine?: string, };
type PrefsReply = { 
/**
 * `absent`（没设过 · 格式比下限老当没有，后者带 `reason`）· `ok` · `unreadable`（读不懂：也照答，不是失败）。
 */
state: FileState, 
/**
 * `unreadable` 时的原因（那一句不带原话）；`absent` 而盘上那份格式比下限老（当没有）⇒ 也带那一句。
 */
reason: string | null, 
/**
 * 带原因时的复制详情。
 */
detail: string | null, 
/**
 * 那份文件的路径（家目录说不出 ⇒ `null`）。
 */
path: string | null, 
/**
 * 照用的那一份。
 */
prefs: Prefs, 
/**
 * 上下文上限那一段标题右侧「已改 N」（覆盖几条；一条都没有 ⇒ `null`），界面照抄。
 */
contextLimitsText: string | null, };
type ResumeWhere = "managed" | "tmux" | "as_started";
type Tab = "show" | "hide";
type Tone = "plain" | "fail" | "now" | "need" | "warn" | "busy" | "offline";
type UndoAt = { page: string, tab?: string, anchor?: string, };
type Words = string;
```
