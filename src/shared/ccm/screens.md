<!-- 生成物，勿手改：由 tests/backend/protocol_doc_gen.rs 从代码生成。重新生成：在 src/backend 下运行 cargo test --lib -- protocol_doc_gen，再运行 bash tests/scripts/bless-golden.sh 拷回 -->

# screens：命令参考

功能 `screens` 登记的 16 条入方向命令，各字段由代码生成。

## 目录

- `screen-open`：开一块屏（缺开屏要的程序当场拒）
- `screen-close`：关一块屏
- `screen-list`：本机存活的屏幕
- `screen-launch`：在屏上起一个程序（经一个托管终端）
- `screen-look`：这块屏此刻的样子：整屏截图的路径 · 有没有人接手 · 控件清单（编号给 screen-act）
- `screen-shot`：截取一张图（可指定区域），返回路径；可投递给该屏幕的所属会话
- `screen-act`：点 · 拖 · 滚 · 按键 · 打字，可按 screen-look 的编号点（有人接手时不送）
- `screen-wait`：等画面不再变 · 等像这张图
- `screen-hands`：人在这块屏上录下的几份（steps.json · sop.md 的路径）
- `screen-replay`：按用户录制的步骤回放，找不到目标时停在当前步骤
- `screen-task`：给该屏幕的操作者会话派发一项任务，返回回执编号
- `screen-task-done`：操作者回报一项任务：结论 · 步骤 · 截图写入该任务的目录，并投递回发起的会话
- `android-shot`：安卓屏：设备截图，回路径与宽高
- `android-tap`：安卓屏：在设备像素点一下（有人接手时不送）
- `android-type`：安卓屏：打一段可打印 ASCII（有人接手时不送）
- `android-tree`：安卓屏：读控件树

## 命令

请求与响应的信封、CLI 的调用方式与协议级错误码见同目录 [SKILL.md](SKILL.md) 的「信封与协议级码」一节。每条命令下方是其请求参数与响应由 Rust 生成的 TS 声明（连同引用到的类型）；多条命令共用的类型只在文末「共用类型」中出现一次。

#### `screen-open`

开一块屏（缺开屏要的程序当场拒）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --screen-open` · 目标机器缺少 `screens` 托管终端所需的程序时不可用（hello 的 `unavailable` 列出该命令，错误码 `no_screen_tools`） · 写入语义：动作（不自动重试）

请求参数 `ScreenOpenReq` · 响应 `ScreenRow`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/screens/TypedCommands.ts`）：

```ts
type ScreenAndroid = { adb: string, serial: string, };
type ScreenOpenReq = { machine: Machine, 
/**
 * 屏幕名（省略 ⇒ 后端按时刻生成）。
 */
name?: string, 
/**
 * `宽x高`（省略 ⇒ 1280x800）。
 */
size?: string, 
/**
 * 打开屏幕的会话（记录到元数据；省略 ⇒ 空）。
 */
owner?: string, 
/**
 * 该屏幕为安卓：屏幕上的模拟器所用的 adb 与序列号（打开屏幕时记录到元数据；该机器 `/dev/kvm` 不可写 ⇒ `no_kvm`）。
 */
android?: ScreenAndroid, 
/**
 * 与屏幕一起启动的操作者会话（工作目录在屏幕的数据目录中，分派任务经 `screen-task`）。
 */
operator?: ScreenOperator, };
type ScreenOperator = { alias?: string, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `ScreenRow`

错误码：`bad_args` · `no_screen_tools` · `no_kvm` · `no_screen` · `operator_failed` · `unknown_machine` · `failed`

#### `screen-close`

关一块屏。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --screen-close` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `ScreenReq` · 响应 `ScreenClosed`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/screens/TypedCommands.ts`）：

```ts
type ScreenClosed = { screen: string, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `ScreenReq`

错误码：`bad_args` · `no_screen` · `unknown_machine` · `failed`

#### `screen-list`

本机存活的屏幕。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --screen-list` · 写入语义：只读（幂等，可安全重试）

请求参数 `ScreenListReq` · 响应 `ScreenList`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/screens/TypedCommands.ts`）：

```ts
type ScreenList = { screens: Array<ScreenRow>, };
type ScreenListReq = { machine: Machine, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `ScreenRow`

错误码：`bad_args` · `no_screen` · `unknown_machine` · `failed`

#### `screen-launch`

在屏上起一个程序（经一个托管终端）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --screen-launch` · 写入语义：动作（不自动重试）

请求参数 `ScreenLaunchReq` · 响应 `ScreenLaunched`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/screens/TypedCommands.ts`）：

```ts
type ScreenLaunchReq = { machine: Machine, screen: string, argv: Array<string>, cwd?: string, };
type ScreenLaunched = { terminal: string, };
```

用到的共用类型（见文末「共用类型」）：`Machine`

错误码：`bad_args` · `no_screen` · `unknown_machine` · `failed`

#### `screen-look`

这块屏此刻的样子：整屏截图的路径 · 有没有人接手 · 控件清单（编号给 screen-act）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --screen-look` · 写入语义：只读（幂等，可安全重试）

请求参数 `ScreenReq` · 响应 `ScreenLook`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/screens/TypedCommands.ts`）：

```ts
type ScreenLook = { shot: ScreenShot, held: boolean, 
/**
 * 控件列表的来源适配器（`atspi` · `canvas` · `canvas+ocr`）。
 */
adapter: string, 
/**
 * 控件列表：每行一个，`#编号 角色 「名称」 [x,y,w,h] 标记…`（编号用于 `screen-act` 的 `target`）。
 */
widgets: Array<string>, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `ScreenReq` · `ScreenShot`

错误码：`bad_args` · `no_screen` · `unknown_machine` · `failed`

#### `screen-shot`

截取一张图（可指定区域），返回路径；可投递给该屏幕的所属会话。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --screen-shot` · 写入语义：只读（幂等，可安全重试）

请求参数 `ScreenShotReq` · 响应 `ScreenShot`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/screens/TypedCommands.ts`）：

```ts
type ScreenShotReq = { machine: Machine, screen: string, region?: ScreenRegion, 
/**
 * 截图后发送给该屏幕的所属会话（一条带路径的消息）；没有所属会话 ⇒ `no_owner`，截图仍保留。默认不发送。
 */
give: boolean, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `ScreenRegion` · `ScreenShot`

错误码：`bad_args` · `no_screen` · `no_owner` · `unknown_machine` · `failed`

#### `screen-act`

点 · 拖 · 滚 · 按键 · 打字，可按 screen-look 的编号点（有人接手时不送）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --screen-act` · 写入语义：动作（不自动重试）

请求参数 `ScreenActReq` · 响应 `ScreenActed`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/screens/TypedCommands.ts`）：

```ts
type ScreenActReq = { machine: Machine, screen: string, action: ScreenAction, 
/**
 * 上一次 `screen-look` 列表中的编号（`#3`）：提供 ⇒ 点击该控件框的中心（覆盖动作中的坐标；拖动时为起点）。
 */
target?: string, };
type ScreenActed = { 
/**
 * 画面变化区域的外框（比较动作前与动作后稳定时的两帧；无变化 ⇒ `null`）。
 */
changed: ScreenRegion | null, 
/**
 * 画面是否已稳定（假 ＝ 达到上限时仍在变化，`changed` 为该时刻的比较结果）。
 */
settled: boolean, 
/**
 * 获得焦点的控件：控件列表中的对应行（`#编号 角色 「名称」 [x,y,w,h] …`，编号用于 `target`）；
 * 没有结构化控件树（画布）· 没有焦点 ⇒ `null`。
 */
focus: string | null, };
type ScreenAction = { "do": "click", 
/**
 * 提供了 `target`（`#编号`）⇒ 可省略，使用该控件框的中心。
 */
x?: number, y?: number, button?: ScreenButton, double?: boolean, } | { "do": "drag", x: number, y: number, to_x: number, to_y: number, } | { "do": "scroll", x?: number, y?: number, down: boolean, steps?: number, } | { "do": "keys", keys: string, } | { "do": "type", text: string, };
type ScreenButton = "left" | "middle" | "right";
```

用到的共用类型（见文末「共用类型」）：`Machine` · `ScreenRegion`

错误码：`bad_args` · `no_screen` · `held_elsewhere` · `no_xdotool` · `no_target` · `unknown_machine` · `failed`

#### `screen-wait`

等画面不再变 · 等像这张图。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --screen-wait` · 写入语义：只读（幂等，可安全重试）

请求参数 `ScreenWaitReq` · 响应 `ScreenDone`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/screens/TypedCommands.ts`）：

```ts
type ScreenUntil = { "until": "stable", quiet_ms?: number, } | { "until": "like", image: string, tolerance?: number, };
type ScreenWaitReq = { machine: Machine, screen: string, until: ScreenUntil, 
/**
 * 期限（默认 10000，上限 60000）。
 */
withinMs?: number, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `ScreenDone`

错误码：`bad_args` · `no_screen` · `timed_out` · `unknown_machine` · `failed`

#### `screen-hands`

人在这块屏上录下的几份（steps.json · sop.md 的路径）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --screen-hands` · 写入语义：只读（幂等，可安全重试）

请求参数 `ScreenHandsReq` · 响应 `ScreenHands`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/screens/TypedCommands.ts`）：

```ts
type ScreenHands = { hands: Array<ScreenHandsRow>, };
type ScreenHandsReq = { machine: Machine, screen: string, n?: number, };
type ScreenHandsRow = { n: number, 
/**
 * 步数。
 */
steps: number, 
/**
 * 参数名（用户输入的文本 · 选择的条目）。
 */
params: Array<string>, stepsPath: string, sopPath: string, 
/**
 * 已完成（用户已交还控制）。
 */
closed: boolean, 
/**
 * 已发送给哪个会话（`nobody` ＝ 没有可发送的会话；空 ＝ 尚未发送）。
 */
delivered: string, };
```

用到的共用类型（见文末「共用类型」）：`Machine`

错误码：`bad_args` · `no_screen` · `unknown_machine` · `failed`

#### `screen-replay`

按用户录制的步骤回放，找不到目标时停在当前步骤。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --screen-replay` · 写入语义：动作（不自动重试）

请求参数 `ScreenReplayReq` · 响应 `ScreenReplayed`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/screens/TypedCommands.ts`）：

```ts
type ScreenReplayReq = { machine: Machine, screen: string, hands: number, params?: { [key in string]: string }, from?: number, until?: number, };
type ScreenReplayed = { "result": "done", steps: number, } | { "result": "stuck", step: number, 
/**
 * `not_found` · `ambiguous`。
 */
why: string, shot: string, widgets: Array<string>, candidates: Array<string>, } | { "result": "paused", step: number, };
```

用到的共用类型（见文末「共用类型」）：`Machine`

错误码：`bad_args` · `no_screen` · `no_hands` · `no_xdotool` · `unknown_machine` · `failed`

#### `screen-task`

给该屏幕的操作者会话派发一项任务，返回回执编号。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --screen-task` · 写入语义：动作（不自动重试）

请求参数 `ScreenTaskReq` · 响应 `ScreenTasked`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/screens/TypedCommands.ts`）：

```ts
type ScreenTaskReq = { machine: Machine, screen: string, 
/**
 * 任务目标（写明验收标准）。
 */
goal: string, params?: { [key in string]: string }, 
/**
 * 期望在几分钟内回复（只写入消息文本与任务记录，后端不计时）。
 */
withinMin?: number, 
/**
 * 结论发回的会话（屏幕所在机器上的；缺失 ⇒ 屏幕的所属会话）。
 */
from?: string, };
type ScreenTasked = { task: number, operator: string, };
```

用到的共用类型（见文末「共用类型」）：`Machine`

错误码：`bad_args` · `no_screen` · `no_operator` · `failed`

#### `screen-task-done`

操作者回报一项任务：结论 · 步骤 · 截图写入该任务的目录，并投递回发起的会话。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --screen-task-done` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `ScreenTaskDoneReq` · 响应 `ScreenTaskDone`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/screens/TypedCommands.ts`）：

```ts
type ScreenTaskDone = { dir: string, report: string, told?: string, };
type ScreenTaskDoneReq = { machine: Machine, screen: string, task: number, verdict: ScreenVerdict, 
/**
 * 一句话结论（依据 · 受阻之处 · 需要询问的问题）。
 */
summary: string, 
/**
 * 执行的步骤，每步一句。
 */
steps?: Array<string>, 
/**
 * 截图（复制到 `tasks/<编号>/shots/`）。
 */
shots?: Array<string>, 
/**
 * 一份 `steps.json`（复制为 `tasks/<编号>/steps.json`）。
 */
stepsJson?: string, 
/**
 * 一份 `sop.md`（复制为 `tasks/<编号>/sop.md`）。
 */
sop?: string, };
type ScreenVerdict = "done" | "failed" | "unsure";
```

用到的共用类型（见文末「共用类型」）：`Machine`

错误码：`bad_args` · `no_screen` · `no_task` · `task_closed` · `failed`

#### `android-shot`

安卓屏：设备截图，回路径与宽高。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --android-shot` · 写入语义：只读（幂等，可安全重试）

请求参数 `ScreenReq` · 响应 `AndroidShot`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/screens/TypedCommands.ts`）：

```ts
type AndroidShot = { path: string, width: number, height: number, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `ScreenReq`

错误码：`bad_args` · `no_screen` · `not_android` · `held_elsewhere` · `adb_failed` · `timed_out` · `unknown_machine` · `failed`

#### `android-tap`

安卓屏：在设备像素点一下（有人接手时不送）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --android-tap` · 写入语义：动作（不自动重试）

请求参数 `AndroidTapReq` · 响应 `ScreenDone`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/screens/TypedCommands.ts`）：

```ts
type AndroidTapReq = { machine: Machine, screen: string, x: number, y: number, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `ScreenDone`

错误码：`bad_args` · `no_screen` · `not_android` · `held_elsewhere` · `adb_failed` · `timed_out` · `unknown_machine` · `failed`

#### `android-type`

安卓屏：打一段可打印 ASCII（有人接手时不送）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --android-type` · 写入语义：动作（不自动重试）

请求参数 `AndroidTypeReq` · 响应 `ScreenDone`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/screens/TypedCommands.ts`）：

```ts
type AndroidTypeReq = { machine: Machine, screen: string, text: string, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `ScreenDone`

错误码：`bad_args` · `no_screen` · `not_android` · `held_elsewhere` · `adb_failed` · `timed_out` · `unknown_machine` · `failed`

#### `android-tree`

安卓屏：读控件树。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --android-tree` · 写入语义：只读（幂等，可安全重试）

请求参数 `ScreenReq` · 响应 `AndroidTree`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/screens/TypedCommands.ts`）：

```ts
type AndroidNode = { text: string, id: string, desc: string, class: string, 
/**
 * 左 · 上 · 右 · 下（设备像素）。
 */
bounds: [number, number, number, number], clickable: boolean, };
type AndroidTree = { nodes: Array<AndroidNode>, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `ScreenReq`

错误码：`bad_args` · `no_screen` · `not_android` · `held_elsewhere` · `adb_failed` · `timed_out` · `unknown_machine` · `failed`

## 共用类型

```ts
type Machine = string;
type ScreenDone = Record<symbol, never>;
type ScreenRegion = { x: number, y: number, width: number, height: number, };
type ScreenReq = { machine: Machine, screen: string, };
type ScreenRow = { screen: string, 
/**
 * X 显示编号。
 */
display: number, width: number, height: number, 
/**
 * 尺寸文本（由该机器生成，界面原样显示）。
 */
size: string, 
/**
 * 打开屏幕的会话（空 ＝ 未提供）。
 */
owner: string, 
/**
 * 当前是否有用户持有输入控制。
 */
held: boolean, 
/**
 * 打开时间（unix 毫秒）。
 */
openedMs: number, 
/**
 * 该屏幕的操作者会话（未启动 ⇒ 缺失）。
 */
operator?: string, };
type ScreenShot = { path: string, width: number, height: number, 
/**
 * 已发送给所属会话（`screen-shot {give}` 时）。
 */
given: boolean, };
```
