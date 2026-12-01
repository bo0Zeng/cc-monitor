<!-- 生成物，勿手改：由 tests/backend/protocol_doc_gen.rs 从代码生成。重新生成：在 src/backend 下运行 cargo test --lib -- protocol_doc_gen，再运行 bash tests/scripts/bless-golden.sh 拷回 -->

# sessions：命令参考

功能 `sessions` 登记的 93 条入方向命令，各字段由代码生成。

## 目录

- `cancel`：取消一条运行中的命令（`target` 为该命令的 `id`）；取消不存在的 id 也返回 `ok`
- `stream-watch`：设置本条流关注的会话（全量替换；从未设置表示关注全部）：不在列表中的会话，其记录行 · 运行表 · 主线外清单 · 实时卡片不推送到本条流（新加入列表的会话为当前每张实时卡片补发一张完整卡片，移出列表的会话移除卡片），会话出现通知 · 状态 · 轮次边界照常推送；主线外清单只推送 `branch` 中请求的会话，并基于客户端已有部分只补缺失内容；返回新加入列表的会话各自从第几行开始推送
- `ping`：存活检测：无载荷，返回 `ok`
- `outcome`：按（命令名，编号）查询本机结果记录中的对应条目：已完成（原响应 ＋ 记录时刻）· 未见过 · 执行中 · 中途中断
- `attach-draft-put`：向一条草稿的附件列表添加若干文件（桌面端放进本机暂存区的文件 ＋ 名称 · 字节）：列表不存在时按会话所在机器新建；返回当前附件列表
- `attach-draft-drop`：✕ 移除草稿附件列表中的一个文件（正在传输时取消传输；已上传完成时在目标机器上删除该编号）；返回当前附件列表
- `attach-draft-retry`：［重试］草稿附件列表：失败的 · 本机副本无法打开的重新排队，已断开的再试一次；返回当前附件列表
- `attach-draft-take`：发送：全部上传完成时返回编号（按顺序）并清空附件列表；仍有未上传完成的返回 `null`
- `attach-draft-view`：草稿附件列表的当前状态（推送帧丢失 · 未带消息体时重新请求）
- `outbox-say`：向一条会话发送一条消息：同一条消息沿用原编号，否则生成新编号放入待发送队列（落盘），并向会话所在机器提交一次；返回本次的结果（请求进行中该消息已有结果时立即返回）
- `outbox-withdraw`：撤回待发送队列中的一条消息：已被拒绝的 · 从未提交出去的在本地移除，状态不明的在本地移除并如实报告，其余的标记为撤回中，并按编号向会话所在机器查询
- `outbox-listed`：提交会话所在机器上该会话列表中的编号（已送达的 · 排队中的）：已送达的移出待发送队列，回执先到的消息出现在列表中即移除
- `outbox-ack`：确认该会话尚未确认的结果，直到指定编号（含）：已确认的不再随视图数据携带
- `outbox-view`：一条会话当前的待发送视图数据（推送帧丢失 · 未带消息体时重新请求）
- `outbox-adopt`：导入旧版界面本地存储中的待发送消息（原样字段，逐条校验结构，编号已存在的不改动；5.2.0 起提供，5.4.0 删除）
- `history-annotate`：改一条历史注解
- `groups-here`：本机的分组与侧栏部分：本机有成员的各分片 ＋ 带分组 · 固定 · 在侧栏上的会话
- `groups-read`：向各机器查询分组部分并合并（含会话侧栏）
- `groups-write`：新建分组 · 重命名 · 解散 · 嵌套 · 侧栏拖动与关闭，分发到各分片
- `groups-here-write`：重命名 · 解散 · 嵌套 · 摆放 · 关闭，只写本机的分片（由本机后端分发）
- `session-self`：我是哪条会话 · 在哪几组 · 组员有谁
- `md-doc`：把一段 Markdown 原文解析为块树，两端按树排版（`as`：`prose` 按原文、`refs` 把相应段落解析为计划节点引用 · `tool_result` 先去掉 Read / Grep 的行号前缀）
- `history-list`：历史页的平铺会话清单
- `history-browse`：历史页的一列（多台机器合并为一列）
- `history-listing`：本机的清单（按标记只返回有变化的部分）
- `history-search`：全文搜索
- `history-search-merge`：在各机器上搜索并合并结果
- `history-run`：一个子运行的记录
- `history-record`：这条会话的记录还在不在
- `history-lines`：按行号取回一段
- `history-image`：按引用取回一张图
- `prose-hl`：拉一段正文的代码高亮
- `history-read`：按字节分页读一份会话
- `history-page`：按字节分页读，出记录行
- `history-turns`：一轮的摘要
- `sessions-needs`：本机上需手动处理的会话清单
- `sessions-needs-merge`：向各机器查询需手动处理的会话，合并为一个排序
- `needs-ask`：待处理请求的 hook 挂起一条请求并等待回答（供 hook 客户端 `--answer-hook` 使用；本连接断开时移除）
- `needs-answer`：回答一条挂起的待处理请求（`needs.ask`）：第一个答案生效，其余返回「别处已答」（`gone` ＋ 说明）
- `history-facts`：会话事实
- `history-branch`：主线外清单
- `history-find`：会话内查找
- `history-index`：会话骨架索引
- `history-user-inputs`：「人说过的话」清单
- `history-tail`：一份会话的末尾部分：客户端已有部分如何衔接，并附第一页正文
- `session-fork`：从某条消息处分叉出一个新会话
- `resync`：手动对齐：重发这条流上的会话状态
- `tasks-list`：一个会话的任务列表
- `terminal-ssh`：为一台机器打开终端时要运行的命令行
- `session-window`：该会话在本机的位置（窗口标签 · 进程链，或原因）
- `session-terminals`：此刻是哪个终端在显示这个会话
- `terminals-list`：本机的终端列表（两种宿主结构相同，每行带宿主）
- `terminals-board-here`：本机「终端」视图的各行（只列 cc-monitor 启动的，已排序、文字已生成）
- `terminals-board`：「终端」视图的列表（向各机器查询并合并：每台机器一组 · 四个筛选项的计数）
- `terminals-end`：跨多台机器结束一批终端（按机器分组执行，按原顺序合并结果说明）
- `monitor-board-here`：监控板中本机的各项（序号 · 是否存活 · 运行中的 agent 数；不识别的不返回）
- `monitor-board`：监控板（向各机器查询并合并：分组 · 组内顺序 · 组头 · 汇总说明）
- `terminal-preview`：抓一个终端的一屏（只抓一次，轮询归调用方）
- `terminal-input`：往一个终端送字或送键（过身份门）
- `terminal-take-input`：替自报的前端接管托管终端的输入
- `terminal-release-input`：交还托管终端的输入
- `session-interrupt`：中断一条会话的当前轮次（不进入输入队列、不更换持有者）
- `terminal-end`：结束名单里的一个终端
- `session-commands`：一条会话可用的斜杠命令与 Skill（内置 ＋ 本项目 ＋ 它所用账号的配置目录）
- `compose-hint`：输入框打 `/` 那张补全列表（命令表按台 · 会话缓存，列表刚打开才重拉）
- `session-model`：切换模型（终端打开时向该 agent 发送对应的命令行，并从记录中读回切换结果；等待用户输入时不发送；终端已关闭时记录下来，下次恢复时按它启动）
- `session-permission`：切换权限模式（终端打开时按该 agent 的循环键，等待重绘并读回，直到切换到目标为止，最多循环一圈；等待用户输入时不按键；终端已关闭时记录下来，下次恢复时按它启动）
- `terminal-follow`：订阅一个终端的画面（有变化时推送整屏，同一时刻只有一帧在途、等待回执；订阅 tmux 终端时目标机器上多一个只读客户端，用户自己配置的 client-attached / client-detached 钩子会被它触发）
- `terminal-follow-ack`：订阅的第 `seq` 帧画完了（画面有变化就推下一帧）
- `terminal-unfollow`：退订一个终端的画面（幂等，不发收尾帧）
- `sessions-stop`：停一批会话（逐个答，一个不成不挡下一个）
- `sessions-batch`：跨多台机器处理一批会话（按机器分组执行，按原顺序合并结果说明）
- `sessions-where`：一批会话各自位于本机的哪个终端
- `session-open`：启动会话 · 恢复 · 附加（一个请求：放在哪里 ＋ 需要打开终端时要运行的命令行）
- `session-arrive`：等起好的会话报到
- `session-open-facts`：起新会话那个框要的事实：最近目录 · 能放在哪几种 · 有哪几家 agent · 分叉时原会话的起法
- `session-open-dir`：起新会话前核一个目录：在不在 · 会用哪个终端名
- `session-queue-put`：往一条会话投一句（排进那条会话的队；同 id 只入队一次，同一端按端序号保序）
- `session-queue-cancel`：从队列中移除一条尚未发送的消息
- `session-queue-read`：一条会话此刻的队列名单
- `session-rewind-options`：编辑已发送的消息时，点击发送后提供哪些选项（如何回退 · 何时回退）
- `aliases-read`：启动文件候选（用于接入设置）
- `profiles-read`：读回配置文件整份：每段自己写的几项 · 能不能用 · 链接还是终端函数 · 表单回填
- `profiles-resolve`：一段合并后的合并表与「等于」行（可按未保存的表单计算）
- `profiles-impact`：这几处改动会让哪几段合下来变（改前改后）
- `profiles-bases`：「基于」下拉能选的几段（选了不成圈）
- `profiles-write`：按条目改配置文件（手写的注释与排版留着），照它补链接 / 终端函数
- `set-plan`：补足一组会话的预览：每行已有几个 · 再起几个 · 进哪个组 · 起不了的原因
- `set-launch`：照存好的一组补足、逐条起：起之前写好组注解，一条不行不挡别的
- `aliases-block-render`：别名块预览
- `aliases-block-install`：别名块装进人选的那份启动文件
- `aliases-block-remove`：别名块卸掉
- `powershell-policy-set`：把该版本 PowerShell 的执行策略设为当前用户 `RemoteSigned`

## 命令

请求与响应的信封、CLI 的调用方式与协议级错误码见同目录 [SKILL.md](SKILL.md) 的「信封与协议级码」一节。每条命令下方是其请求参数与响应由 Rust 生成的 TS 声明（连同引用到的类型）；多条命令共用的类型只在文末「共用类型」中出现一次。

#### `cancel`

取消一条运行中的命令（`target` 为该命令的 `id`）；取消不存在的 id 也返回 `ok`。

接受 `args` · 在连接内直接完成 · 仅在流上可用 · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `CancelReq` · 响应 `null`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type CancelReq = { 
/**
 * 要撤的那条命令的 `id`；撤不存在的也回 `ok`。
 */
target: string, };
```

错误码：`bad_args`

#### `stream-watch`

设置本条流关注的会话（全量替换；从未设置表示关注全部）：不在列表中的会话，其记录行 · 运行表 · 主线外清单 · 实时卡片不推送到本条流（新加入列表的会话为当前每张实时卡片补发一张完整卡片，移出列表的会话移除卡片），会话出现通知 · 状态 · 轮次边界照常推送；主线外清单只推送 `branch` 中请求的会话，并基于客户端已有部分只补缺失内容；返回新加入列表的会话各自从第几行开始推送。

接受 `args` · 在连接内直接完成 · 仅在流上可用 · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `WatchAsk` · 响应 `WatchReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type BranchHeld = { sid: string, path?: string | null, 
/**
 * 本地副本的前几条（取本地最后一帧 `session_branch` 的 `at + off.len()`；本地没有时为 `0`）。
 */
at?: number, sum?: string | null, };
type WatchAsk = { 
/**
 * 订阅的会话 id（为空 ＝ 不订阅任何会话）。
 */
sids: Array<string>, 
/**
 * 需要哪些会话的主线外列表、本地各已有什么（可缺省 ＝ 一份都不要）。
 */
branch?: Array<BranchHeld>, 
/**
 * 本地仍保留记录、需要该机器说明其去向的会话 id：该机器报完列表后仍未提及的，这条连接收到一帧「已结束」（可缺省 ＝ 一个都没有）。
 */
kept?: Array<string>, };
type WatchFrom = { 
/**
 * 会话 id。
 */
sid: string, 
/**
 * 该会话记录在所在机器上的绝对路径。
 */
path: string, 
/**
 * 这条流从这一行起推送它。
 */
seq: number, };
type WatchReply = { 
/**
 * 刚加入订阅列表的会话，每份记录一项（已在列表中的不返回）。
 */
from: Array<WatchFrom>, };
```

错误码：`bad_args`

#### `ping`

存活检测：无载荷，返回 `ok`。

不接受 `args` · 可取消 · CLI：`ccm -- --ping` · 写入语义：只读（幂等，可安全重试）

请求参数 `NoArgs` · 响应 `null`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

用到的共用类型（见文末「共用类型」）：`NoArgs`

错误码：`bad_args`

#### `outcome`

按（命令名，编号）查询本机结果记录中的对应条目：已完成（原响应 ＋ 记录时刻）· 未见过 · 执行中 · 中途中断。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --outcome` · 写入语义：只读（幂等，可安全重试）

请求参数 `OutcomeReq` · 响应 `OutcomeReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type OutcomeReply = { "state": "done", reply: unknown, atMs: number, } | { "state": "unseen" } | { "state": "doing" } | { "state": "cut" };
type OutcomeReq = { 
/**
 * 原命令的线上名（如 `bus-send`）。
 */
cmd: string, 
/**
 * 发起方铸的那个编号（原命令入参里带键的那一格）。
 */
key: string, };
```

错误码：`bad_args` · `bad_key` · `io_failed`

#### `attach-draft-put`

向一条草稿的附件列表添加若干文件（桌面端放进本机暂存区的文件 ＋ 名称 · 字节）：列表不存在时按会话所在机器新建；返回当前附件列表。

接受 `args` · 可取消 · CLI：`ccm -- --attach-draft-put` · 写入语义：动作（不自动重试）

请求参数 `AttachDraftPutReq` · 响应 `AttachDraftShown`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type AttachDraftCard = { key: string, name: string, 
/**
 * 桌面端写好的文件（本机暂存区 `~/.cc-monitor/staging/<32 位十六进制>.part`；其他位置则判为「本机副本开不了」）。目录时为空。
 */
path: string, bytes: number, dir?: boolean, };
type AttachDraftPutReq = { 
/**
 * 草稿编号（由界面编号，每个窗口每条会话一个）。
 */
draft: string, 
/**
 * 会话所在的机器（本机为 `<local>`）。
 */
machine: Machine, sid: Sid, cards: Array<AttachDraftCard>, };
```

用到的共用类型（见文末「共用类型」）：`AttachAct` · `AttachCardPhase` · `AttachDraftShown` · `AttachDraftShownCard` · `AttachFaceNote` · `FileClass` · `Machine` · `Sid`

错误码：`bad_args`

#### `attach-draft-drop`

✕ 移除草稿附件列表中的一个文件（正在传输时取消传输；已上传完成时在目标机器上删除该编号）；返回当前附件列表。

接受 `args` · 可取消 · CLI：`ccm -- --attach-draft-drop` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `AttachDraftDropReq` · 响应 `AttachDraftShown`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type AttachDraftDropReq = { draft: string, key: string, };
```

用到的共用类型（见文末「共用类型」）：`AttachAct` · `AttachCardPhase` · `AttachDraftShown` · `AttachDraftShownCard` · `AttachFaceNote` · `FileClass`

错误码：`bad_args`

#### `attach-draft-retry`

［重试］草稿附件列表：失败的 · 本机副本无法打开的重新排队，已断开的再试一次；返回当前附件列表。

接受 `args` · 可取消 · CLI：`ccm -- --attach-draft-retry` · 写入语义：动作（不自动重试）

请求参数 `AttachDraftRetryReq` · 响应 `AttachDraftShown`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type AttachDraftRetryReq = { draft: string, };
```

用到的共用类型（见文末「共用类型」）：`AttachAct` · `AttachCardPhase` · `AttachDraftShown` · `AttachDraftShownCard` · `AttachFaceNote` · `FileClass`

错误码：`bad_args`

#### `attach-draft-take`

发送：全部上传完成时返回编号（按顺序）并清空附件列表；仍有未上传完成的返回 `null`。

接受 `args` · 可取消 · CLI：`ccm -- --attach-draft-take` · 写入语义：动作（不自动重试）

请求参数 `AttachDraftTakeReq` · 响应 `AttachDraftTaken`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type AttachDraftTakeReq = { draft: string, };
type AttachDraftTaken = { ids: Array<string> | null, };
```

错误码：`bad_args`

#### `attach-draft-view`

草稿附件列表的当前状态（推送帧丢失 · 未带消息体时重新请求）。

接受 `args` · 可取消 · CLI：`ccm -- --attach-draft-view` · 写入语义：只读（幂等，可安全重试）

请求参数 `AttachDraftViewReq` · 响应 `AttachDraftShown`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type AttachDraftViewReq = { draft: string, };
```

用到的共用类型（见文末「共用类型」）：`AttachAct` · `AttachCardPhase` · `AttachDraftShown` · `AttachDraftShownCard` · `AttachFaceNote` · `FileClass`

错误码：`bad_args`

#### `outbox-say`

向一条会话发送一条消息：同一条消息沿用原编号，否则生成新编号放入待发送队列（落盘），并向会话所在机器提交一次；返回本次的结果（请求进行中该消息已有结果时立即返回）。

接受 `args` · 可取消 · CLI：`ccm -- --outbox-say` · 写入语义：动作（不自动重试）

请求参数 `OutboxSayReq` · 响应 `OutboxEnd`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type OutboxEnd = { "at": "receipt", said: string, } | { "at": "sent" } | { "at": "refused", said: string, } | { "at": "none", said: string, } | { "at": "unclear" } | { "at": "cancelled" };
type OutboxSayReq = { machine: Machine, sid: Sid, text: string, 
/**
 * 随这条消息发送的附件编号（按顺序）；缺省为不带。
 */
attachments?: Array<string>, 
/**
 * 对已发送消息的编辑：投递时先回退到 `rewind.to` 之前；普通消息不带。
 */
rewind?: Rewind, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `Rewind` · `Sid`

错误码：`bad_args` · `io_failed` · `outbox_unreadable`

#### `outbox-withdraw`

撤回待发送队列中的一条消息：已被拒绝的 · 从未提交出去的在本地移除，状态不明的在本地移除并如实报告，其余的标记为撤回中，并按编号向会话所在机器查询。

接受 `args` · 可取消 · CLI：`ccm -- --outbox-withdraw` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `OutboxWithdrawReq` · 响应 `OutboxWithdrawn`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type OutboxWithdrawReq = { machine: Machine, sid: Sid, id: string, };
type OutboxWithdrawn = { "at": "back", queue?: QueueList, } | { "at": "in", said: string, queue: QueueList, } | { "at": "lost", said: string, detail: string, } | { "at": "ignored" };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `QueueItem` · `QueueList` · `Rewind` · `Sid`

错误码：`bad_args` · `io_failed` · `outbox_unreadable`

#### `outbox-listed`

提交会话所在机器上该会话列表中的编号（已送达的 · 排队中的）：已送达的移出待发送队列，回执先到的消息出现在列表中即移除。

接受 `args` · 可取消 · CLI：`ccm -- --outbox-listed` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `OutboxListedReq` · 响应 `null`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type OutboxListedReq = { machine: Machine, sid: Sid, sent: Array<string>, queued: Array<string>, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `Sid`

错误码：`bad_args` · `io_failed` · `outbox_unreadable`

#### `outbox-ack`

确认该会话尚未确认的结果，直到指定编号（含）：已确认的不再随视图数据携带。

接受 `args` · 可取消 · CLI：`ccm -- --outbox-ack` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `OutboxAckReq` · 响应 `null`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type OutboxAckReq = { machine: Machine, sid: Sid, upto: number, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `Sid`

错误码：`bad_args` · `io_failed` · `outbox_unreadable`

#### `outbox-view`

一条会话当前的待发送视图数据（推送帧丢失 · 未带消息体时重新请求）。

接受 `args` · 可取消 · CLI：`ccm -- --outbox-view` · 写入语义：只读（幂等，可安全重试）

请求参数 `OutboxViewReq` · 响应 `OutboxShown`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type OutboxLanded = { id: string, text: string, said: string, };
type OutboxNote = { n: number, id: string, text: string, 
/**
 * 对已发送消息的编辑：回退到哪条消息之前（草稿据此记录）；普通消息时省略。
 */
rewindTo?: string, 
/**
 * 这条消息带有附件。
 */
carried: boolean, what: OutboxNoteAt, };
type OutboxNoteAt = { "at": "receipt", said: string, } | { "at": "sent" } | { "at": "refused", said: string, } | { "at": "unclear" } | { "at": "back", queue?: QueueList, } | { "at": "in", said: string, queue: QueueList, } | { "at": "lost", said: string, detail: string, };
type OutboxRow = { id: string, text: string, 
/**
 * 该消息当前状态。
 */
said: string, tone: "plain" | "faint" | "refused", 
/**
 * 是否显示［撤回］。
 */
withdrawable: boolean, };
type OutboxShown = { machine: Machine, sid: Sid, 
/**
 * 输入框上方的待发送栏（先提交的在前）。
 */
rows: Array<OutboxRow>, landed: Array<OutboxLanded>, 
/**
 * 编辑框中［回退并发送］应置灰的几个 `to`：上一版仍在撤回中 · 无法确定。
 */
editHeld: Array<string>, editUnclear: Array<string>, 
/**
 * 尚未确认的结果（先产生的在前）。
 */
ends: Array<OutboxNote>, };
type OutboxViewReq = { machine: Machine, sid: Sid, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `QueueItem` · `QueueList` · `Rewind` · `Sid`

错误码：`bad_args` · `io_failed` · `outbox_unreadable`

#### `outbox-adopt`

导入旧版界面本地存储中的待发送消息（原样字段，逐条校验结构，编号已存在的不改动；5.2.0 起提供，5.4.0 删除）。

接受 `args` · 可取消 · CLI：`ccm -- --outbox-adopt` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `OutboxAdoptReq` · 响应 `OutboxAdopted`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type OutboxAdoptReq = { pending: unknown, };
type OutboxAdopted = { took: number, dropped: number, };
```

错误码：`bad_args` · `io_failed` · `outbox_unreadable`

#### `history-annotate`

改一条历史注解。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --history-annotate` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `AnnotateReq` · 响应 `Annotated`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type AnnotateReq = { 
/**
 * 会话 id。
 */
sid: string, 
/**
 * 要改的那几格。
 */
patch: Patch, };
type Annotated = { entry: Entry, 
/**
 * 改之前改过的名（没有 ⇒ `null`）：撤销改名照它交回去（`null` ⇒ 交空串，回到原标题）—— 标签页上只有定好的名，不知道这一格。
 */
prev_title: string | null, };
type Patch = { 
/**
 * 星标。
 */
starred?: boolean | null, 
/**
 * 自定义标题：`null` = 不改；空白串 = 清空（也认蛇形 `custom_title`）。
 */
customTitle?: string | null, 
/**
 * 无人答时自动答：`{afterMin, say?}`，`afterMin: 0` 摘掉（关）；没给 `say` ⇒ 留着原来那一句、空白 ⇒ 回到缺省；值怎么算数由 `history_annotations::auto_checked` 判。
 */
autoAnswer?: AutoAnswer | null, 
/**
 * 固定。
 */
pinned?: boolean | null, };
```

用到的共用类型（见文末「共用类型」）：`AutoAnswer` · `Entry` · `Hide` · `ResumeWith`

错误码：`bad_args` · `annotations_unreadable` · `io_failed` · `no_annotations`

#### `groups-here`

本机的分组与侧栏部分：本机有成员的各分片 ＋ 带分组 · 固定 · 在侧栏上的会话。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --groups-here` · 写入语义：只读（幂等，可安全重试）

请求参数 `NoArgs` · 响应 `GroupsHere`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type GroupsHere = { groups: Array<HereGroup>, members: Array<HereMember>, };
type HereMember = { sid: string, groups: Array<string>, pinned: boolean, face: SessionFace, facts: MemberFacts, 
/**
 * 会话栏上的顺序（分数索引字符串，存储在会话所在机器的注解中；未调整过时省略）。
 */
rank?: string, 
/**
 * 启动时刻（毫秒，取自该机器列表中的对应行；列表中没有时省略）。
 */
started?: number, 
/**
 * 该机器判定其当前是否在会话栏上（只因组 · 固定而带上、不在会话栏上的为假）。
 */
bar?: boolean, };
```

用到的共用类型（见文末「共用类型」）：`Allow` · `AskEnd` · `AskKind` · `CanClose` · `CanSay` · `CanView` · `FactsClock` · `HereGroup` · `Life` · `MemberFacts` · `Needs` · `NeedsAsk` · `NeedsAskRun` · `NeedsChoice` · `NeedsChoiceLook` · `NeedsChoiceRow` · `NeedsKind` · `NeedsNote` · `NeedsQuestion` · `NeedsQuestionOption` · `NoArgs` · `SessionActivity` · `SessionCan` · `SessionDot` · `SessionFace` · `TermOpen` · `Tone` · `Words`

错误码：`bad_args` · `failed`

#### `groups-read`

向各机器查询分组部分并合并（含会话侧栏）。

接受 `args` · 可取消 · 仅在流上可用 · 写入语义：只读（幂等，可安全重试）

请求参数 `GroupsReadReq` · 响应 `GroupsRead`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type BarRow = { "is": "group", id: string, indent: number, folded: boolean, } | { "is": "tab" } & BarTab;
type BarTab = { origin: string, sid: string, indent: number, 
/**
 * 显示在哪个组下（只显示在一处；顶层时省略）。
 */
group?: string, 
/**
 * 机器标签（会话栏跨越多台机器、且这条会话在其他机器上时为该机器的名称）。
 */
machine?: string, pinned: boolean, rank?: string, started?: number, face: SessionFace, facts: MemberFacts, };
type GroupsMachine = { origin: string, read: HistoryMachineRead, };
type GroupsRead = { 
/**
 * 各组：按先序（兄弟组按创建顺序、再按 id）；隐藏组始终在最后。
 */
groups: Array<GroupRead>, 
/**
 * 各机器上已固定的会话（无论是否在组中），格式同组员。
 */
pinned: Array<GroupMember>, 
/**
 * 所请求的每台机器本次的结果（按请求顺序）。
 */
machines: Array<GroupsMachine>, 
/**
 * 会话栏：按显示顺序平铺（`face_core::bar::lay`）。
 */
bar: Array<BarRow>, };
type GroupsReadReq = Record<symbol, never>;
```

用到的共用类型（见文末「共用类型」）：`Allow` · `AskEnd` · `AskKind` · `CanClose` · `CanSay` · `CanView` · `FactsClock` · `GroupCan` · `GroupCount` · `GroupKind` · `GroupKnown` · `GroupMember` · `GroupRead` · `HistoryMachineRead` · `Life` · `MemberFacts` · `Needs` · `NeedsAsk` · `NeedsAskRun` · `NeedsChoice` · `NeedsChoiceLook` · `NeedsChoiceRow` · `NeedsKind` · `NeedsNote` · `NeedsQuestion` · `NeedsQuestionOption` · `SessionActivity` · `SessionCan` · `SessionDot` · `SessionFace` · `TermOpen` · `Tone` · `Words`

错误码：`bad_args`

#### `groups-write`

新建分组 · 重命名 · 解散 · 嵌套 · 侧栏拖动与关闭，分发到各分片。

接受 `args` · 可取消 · 仅在流上可用 · 写入语义：动作（不自动重试）

请求参数 `GroupsWriteReq` · 响应 `GroupsWritten`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type BarTo = { "is": "before", item: SessionItem, } | { "is": "after", item: SessionItem, } | { "is": "into", group: string, } | { "is": "onto", item: SessionItem, } | { "is": "top" };
type BarWhat = { "is": "tabs", items: Array<SessionItem>, } | { "is": "group", id: string, };
type GroupMissed = { origin: string, 
/**
 * 写那一问写出去之后断（码 `unsure`）⇒ 真：那台做没做说不清，不说成没送到；两样都照样记欠（改名 · 解散再发无害）。
 */
unsure: boolean, why: string, };
type GroupsWriteReq = { "op": "make", name: string, } | { "op": "make_for", items: Array<SessionItem>, } | { "op": "rename", id: string, name: string, } | { "op": "dissolve", id: string, } | { "op": "nest", id: string, into?: string, } | { "op": "bar_move", what: BarWhat, to: BarTo, } | { "op": "dismiss", items: Array<SessionItem>, };
type GroupsWritten = { "is": "made" } & HereGroup | { "is": "sent", id: string, missed: Array<GroupMissed>, 
/**
 * 撤销交的那几问（解散：各片摘掉的那几条用那一片原来的记录进回去，同一个 id；原样交回本机 `sessions-batch`）；改名 ⇒ 空。
 */
undo: Array<SessionsBatchReq>, 
/**
 * 撤销要再交回本机 `groups-write` 的那几问（嵌套：嵌回原来的父组）；别的 ⇒ 空。
 */
regroup?: Array<GroupsWriteReq>, } | { "is": "placed", missed: Array<GroupMissed>, made?: HereGroup, };
```

用到的共用类型（见文末「共用类型」）：`HereGroup` · `Launch` · `Machine` · `SessionItem` · `SessionsBatchReq` · `SessionsOp` · `Sid`

错误码：`bad_args` · `annotations_unreadable` · `io_failed` · `no_annotations`

#### `groups-here-write`

重命名 · 解散 · 嵌套 · 摆放 · 关闭，只写本机的分片（由本机后端分发）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --groups-here-write` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `GroupsHereWriteReq` · 响应 `GroupsHereWritten`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type GroupsHereWriteReq = { "op": "rename", id: string, name: string, } | { "op": "dissolve", id: string, } | { "op": "nest", id: string, chain: Array<HereGroup>, } | { "op": "place", items: Array<Placed>, chain: Array<HereGroup>, } | { "op": "dismiss", sids: Array<string>, };
type GroupsHereWritten = { undo: Array<SessionsBatchReq>, named?: number, 
/**
 * 嵌套写入后该分片中该组的父组计数（该分片没有该组的记录 · 其他写入方式时没有）：之后未送达该机器的嵌套据此判定。
 */
parentRev?: number, };
type Placed = { sid: string, rank?: string, join?: string, leave?: string, };
```

用到的共用类型（见文末「共用类型」）：`HereGroup` · `Launch` · `Machine` · `SessionItem` · `SessionsBatchReq` · `SessionsOp` · `Sid`

错误码：`bad_args` · `annotations_unreadable` · `io_failed` · `no_annotations`

#### `session-self`

我是哪条会话 · 在哪几组 · 组员有谁。

接受 `args` · 可取消 · CLI：`ccm -- --session-self` · 写入语义：只读（幂等，可安全重试）

请求参数 `NoArgs` · 响应 `SessionSelf`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type Looked = "every" | "this_machine" | "nothing";
type SessionSelf = { 
/**
 * 我是哪条会话（这台的）。
 */
sid: string, 
/**
 * 我在的那几组（组员整组）。
 */
groups: Array<GroupRead>, looked: Looked, };
```

用到的共用类型（见文末「共用类型」）：`Allow` · `AskEnd` · `AskKind` · `CanClose` · `CanSay` · `CanView` · `FactsClock` · `GroupCan` · `GroupCount` · `GroupKind` · `GroupKnown` · `GroupMember` · `GroupRead` · `Life` · `MemberFacts` · `Needs` · `NeedsAsk` · `NeedsAskRun` · `NeedsChoice` · `NeedsChoiceLook` · `NeedsChoiceRow` · `NeedsKind` · `NeedsNote` · `NeedsQuestion` · `NeedsQuestionOption` · `NoArgs` · `SessionActivity` · `SessionCan` · `SessionDot` · `SessionFace` · `TermOpen` · `Tone` · `Words`

错误码：`bad_args` · `not_in_session`

#### `md-doc`

把一段 Markdown 原文解析为块树，两端按树排版（`as`：`prose` 按原文、`refs` 把相应段落解析为计划节点引用 · `tool_result` 先去掉 Read / Grep 的行号前缀）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --md-doc` · 写入语义：只读（幂等，可安全重试）

请求参数 `MdDocReq` · 响应 `Doc`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type MdAs = "prose" | "tool_result";
type MdDocReq = { text: string, as: MdAs, 
/**
 * 原文里提到的格（pb 给的 UTF-16 起止，计划格的正文带着）：那几段解成引用节点，标题留空、由界面照编号写。只认 `prose`。
 */
refs: Array<PlanRef>, };
type PlanRef = { start: number, end: number, ids: Array<string>, };
```

用到的共用类型（见文末「共用类型」）：`AlertKind` · `Doc` · `Inl` · `InlNode` · `MathBox` · `MathItem` · `MathPath` · `MdAlign` · `MdBlock` · `MdItem` · `MdNote`

错误码：`bad_args`

#### `history-list`

历史页的平铺会话清单。

接受 `args` · 可取消 · 接受 `view`（整个响应为 `history_list`） · CLI：`ccm -- --history-list` · 写入语义：只读（幂等，可安全重试）

请求参数 `HistoryListReq` · 响应 `SyncPatch<HistoryHead, HistoryRow>`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type HistoryHead = { groups: Array<HistoryGroup>, 
/**
 * 注解未能合并时的说明；合并成功时为 `null`。
 */
notice: string | null, };
type HistoryListReq = { 
/**
 * 请求的目标机器（行与组都标注它）：本机为字面量 `"<local>"`，其他机器为机器表中的名称。查询其他机器时必须带期限（请求信封 `within_ms`）：等待时长由发起方决定，未带时返回 `bad_args`。
 */
origin: Machine, 
/**
 * 只要该会话的那一行（独立查看窗口；其他筛选条件一概忽略、不补父会话）。格式同 `history-record`（`[A-Za-z0-9-]`，1..=64）。
 */
sid?: string, 
/**
 * 只保留显示标题 · 第一句 · 项目名中包含这些文字的（不区分大小写，子串匹配；不匹配路径、不搜索内容 —— 内容搜索使用 `history-search`）。
 */
query?: string, 
/**
 * 缺省为按最后活动排序。
 */
sort?: HistorySort, 
/**
 * 只保留该键（同 `sort`）落在最近 N 天内的（1–3650）。
 */
within_days?: number, 
/**
 * `true` 时也输出隐藏的会话（默认不输出）。
 */
hidden?: boolean, 
/**
 * 上次请求响应的版本标记（原样传回）：匹配时表示无变化 · 只返回变化的行；缺省 · 不匹配（该机器重启过 · 请求条件已变）时返回全量。
 */
held?: SyncHeld, 
/**
 * 只要排序后的一个窗口（`limit` 1–20000）；缺省为前 2000 行。总数在响应的头部。
 */
range?: SyncRange, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `Allow` · `AskEnd` · `AskKind` · `Can` · `CanClose` · `CanDelete` · `CanResume` · `CanSay` · `CanView` · `FactsClock` · `Hidden` · `HiddenBy` · `HistoryGroup` · `HistoryRow` · `HistorySort` · `Life` · `Machine` · `Needs` · `NeedsAsk` · `NeedsAskRun` · `NeedsChoice` · `NeedsChoiceLook` · `NeedsChoiceRow` · `NeedsKind` · `NeedsNote` · `NeedsQuestion` · `NeedsQuestionOption` · `RowArchive` · `SeenAt` · `SessionActivity` · `SessionCan` · `SessionDot` · `SessionFace` · `SyncHead` · `SyncHeld` · `SyncPatch` · `SyncRange` · `TermOpen` · `Tone` · `Words`

错误码：`bad_args` · `failed` · `unreachable` · `resident_absent` · `unknown_machine`

#### `history-browse`

历史页的一列（多台机器合并为一列）。

接受 `args` · 可取消 · CLI：`ccm -- --history-browse` · 写入语义：只读（幂等，可安全重试）

请求参数 `HistoryBrowseReq` · 响应 `SyncPatch<HistoryBrowseHead, HistoryLine>`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type HistoryBrowseHead = { 
/**
 * 问到的每台（先后同入参：这台在前）。
 */
machines: Array<HistoryMachine>, 
/**
 * 组里一共几个会话（几个项目只进列表头那一句 `said`）。
 */
grouped: number, 
/**
 * 按时间看的段头（按项目看 ⇒ 空）。
 */
sections: Array<HistorySection>, 
/**
 * 列表头那一句（按时间 ⇒ 几个会话；按项目 ⇒ 几个项目 · 几个会话），界面照抄。
 */
said: string, };
type HistoryBrowseReq = { 
/**
 * 带不带这台。
 */
here: boolean, 
/**
 * 远端那几台（并列时同一刻的行照这台 · 再照这里的先后）。
 */
remotes: Array<string>, 
/**
 * 先同步这几台的副本再答（开页 · 刷新 · 勾回一台；别的时候空）；须在 `remotes` 里。带了要带期限（请求信封 `within_ms`）：等多久归发起方。
 */
fresh: Array<string>, 
/**
 * 同 `history-list`。
 */
query?: string, sort?: HistorySort, within_days?: number, hidden?: boolean, 
/**
 * 怎么看。
 */
by: HistoryBy, 
/**
 * 按项目看时哪几组开着（搜着字时一律开着）。
 */
groups: HistoryFold, 
/**
 * 展开了分叉的那几行。
 */
forks: Array<HistoryRowId>, 
/**
 * 要哪一窗（`limit` 1–2000）。总数在回包的头里。
 */
range: SyncRange, };
type HistoryBy = "time" | "project";
type HistoryFold = { open: boolean, except: Array<HistoryGroupId>, };
type HistoryGroupId = { 
/**
 * 哪台（这台逐字 `"<local>"`）。
 */
origin: Machine, key: string, };
type HistoryLine = { "kind": "group", group: HistoryGroup, open: boolean, } | { "kind": "row", row: HistoryRow, child: boolean, forks: number, forksOpen: boolean, orphan: boolean, 
/**
 * 「分叉 N」那颗的字（没有分叉 ⇒ 缺），界面照抄。
 */
forksText: string | null, };
type HistoryMachine = { 
/**
 * 哪台（这台逐字 `"<local>"`）。
 */
origin: Machine, 
/**
 * 那台筛好的几行（算上只为挂住分叉才带上的父会话）。
 */
total: number, read: HistoryMachineRead, 
/**
 * 远端那台：这一问读到的那份副本的代号（每换一次就变大，`remote_listing` 那一格）。几问的回包先后不定，
 * 界面同一台只认代号不比已画的小的那一包。这台 · 那台从没读过 ⇒ 不上线。
 */
seen?: number, };
type HistoryRowId = { 
/**
 * 哪台（这台逐字 `"<local>"`）。
 */
origin: Machine, sid: string, };
type HistorySection = { at: number, text: string, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `Allow` · `AskEnd` · `AskKind` · `Can` · `CanClose` · `CanDelete` · `CanResume` · `CanSay` · `CanView` · `FactsClock` · `Hidden` · `HiddenBy` · `HistoryGroup` · `HistoryMachineRead` · `HistoryRow` · `HistorySort` · `Life` · `Machine` · `Needs` · `NeedsAsk` · `NeedsAskRun` · `NeedsChoice` · `NeedsChoiceLook` · `NeedsChoiceRow` · `NeedsKind` · `NeedsNote` · `NeedsQuestion` · `NeedsQuestionOption` · `RowArchive` · `SeenAt` · `SessionActivity` · `SessionCan` · `SessionDot` · `SessionFace` · `SyncHead` · `SyncHeld` · `SyncPatch` · `SyncRange` · `TermOpen` · `Tone` · `Words`

错误码：`bad_args` · `failed`

#### `history-listing`

本机的清单（按标记只返回有变化的部分）。

接受 `args` · 可取消 · CLI：`ccm -- --history-listing` · 写入语义：只读（幂等，可安全重试）

请求参数 `HistoryListingReq` · 响应 `SyncPatch<HistoryListingHead, HistoryRawRow>`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type HistoryFailedDir = { agent: AgentKind, projectDir: string, error: string, };
type HistoryListingHead = { failed: Array<HistoryFailedDir>, annotations: { [key in string]: Entry } | null, annotationsNotice: string | null, rules: Rules, };
type HistoryListingReq = { held: SyncHeld | null, };
type HistoryRawRow = { 
/**
 * agent 类型（按记录文件所在的目录树识别）；无法识别时省略。
 */
agent?: AgentKind, sessionId: string, projectPath: string, projectName: string, aiTitle: string | null, firstUserExcerpt: string, 
/**
 * 显示标题（用户改过的另存于 `customTitle`）：与全文搜索使用同一条规则。
 */
title: string, startedAt: number, updatedAt: number, jsonlPath: string, 
/**
 * 本机判定的该会话生命周期状态（无法判定：合成历史没有 pidfile 时为不确定）。
 */
life: Life, 
/**
 * 本机判定的该会话所在位置（会话存活且挂在本机终端列表中时才有）；省略表示未知。查看端据此生成这一行的会话视图（不另行判定）。
 */
housed?: SessionContainer, 
/**
 * 本机判定：该会话挂着的请求当前可以在界面中处理（登记表中最早挂上的那一条，后端 `wire::answerable`）。
 * 查看端据此生成这一行的会话视图（等待用户处理时为待处理请求），不查询自己的登记表（远程机器的请求只挂在该机器上）。省略表示否。
 */
asks: boolean, messageCountApprox: number, isBg: boolean, 
/**
 * 一次性会话（`claude -p` 一类）：由该机器的记录或该机器当前存活的进程给出；隐藏判定依据它。
 */
once: boolean, starred: boolean, customTitle: string | null, 
/**
 * 启动会话时给出的 `--tab` 字段（该机器的启动记录）；未给出时省略。
 */
launchTab?: LaunchTab, 
/**
 * 主会话（该机器记录的会话派生关系）；没有时省略。
 */
parent?: string, forkedFromSessionId?: string, 
/**
 * 读取该组所用的键（记录目录名 · 合成历史 `<kind>:<cwd>`）。
 */
projectDir: string, 
/**
 * 分组键：agent 类型 ＋ 真实目录。
 */
group: string, lastAccount?: string, };
type LaunchTab = { tab: Tab, alias?: string, };
type Rules = { childTab: Tab, bgTab: Tab, };
type SessionContainer = { "host": "tmux", terminal?: string, } | { "host": "managed", terminal?: string, } | { "host": "none" };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `AutoAnswer` · `Entry` · `Hide` · `Life` · `ResumeWith` · `SeenAt` · `SessionActivity` · `SyncHead` · `SyncHeld` · `SyncPatch` · `Tab` · `Words`

错误码：`bad_args` · `failed`

#### `history-search`

全文搜索。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --history-search` · 写入语义：只读（幂等，可安全重试）

请求参数 `HistorySearchReq` · 响应 `HistorySearchReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type HistorySearchReply = { 
/**
 * 每命中会话一行，最近优先。
 */
sessions: Array<SearchRow>, 
/**
 * 本次有几份会话记录无法读取、未被搜索。
 */
unreadable: number, 
/**
 * 内容搜索不覆盖、且本机上有其会话记录的 agent 类型（面向用户的名称）。
 */
skipped: Array<string>, 
/**
 * 请求带了 `session_limit` 或 `after` 时，`sessions` 是分页后的一页，该字段说明总行数与如何续读；未带时省略（`sessions` 为全量）。
 */
page?: ListPage, };
type SearchRow = { 
/**
 * 行尾的字段。
 */
atText: string, 
/**
 * 内容头部的一段。
 */
spanText: string, 
/**
 * 显示名称：改过的名称优先于该机器扫描出的标题（同历史列表对应行的 `label`）。
 */
label: string, 
/**
 * 星标（该机器的注解）。
 */
starred: boolean, 
/**
 * 隐藏字段（由该机器判定，与历史列表对应行使用同一条规则）；不隐藏时为 `null`。
 */
hidden: Hidden | null, 
/**
 * 菜单中的归档项（由该机器按该 agent 的归档接口写好，与历史列表对应行的 `archive` 相同）；该 agent 不支持归档时为 `null`（不显示该项）。
 */
archive: RowArchive | null, 
/**
 * 该会话的 agent 类型（线上的 kind）：恢复时按它启动。全文搜索只扫描记录树，因此都是记录树对应的 agent 类型。
 */
agent: AgentKind, sessionId: string, projectPath: string, projectName: string, jsonlPath: string, 
/**
 * 显示标题（ai-title / 首条 user 摘要 / sid 前 8 位之一）。
 */
title: string, 
/**
 * 记录文件最后修改时间（毫秒）。
 */
updatedAt: number, hits: Array<SearchHit>, 
/**
 * `hits` 之外这个会话还有几处命中。
 */
moreHits: number, 
/**
 * 本会话有命中因「全局 snippet 预算用完」被截掉。
 */
hitsTruncated: boolean, 
/**
 * 后台分叉会话。
 */
isBg: boolean, 
/**
 * 由该机器判定：该会话可执行的操作（与历史列表的行使用同一套规则）。
 */
can: Can, 
/**
 * 该机器当前对该会话的说明（同历史列表对应行的 `face`）。
 */
face: SessionFace, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `Allow` · `AskEnd` · `AskKind` · `Can` · `CanClose` · `CanDelete` · `CanResume` · `CanSay` · `CanView` · `FactsClock` · `Hidden` · `HiddenBy` · `HistorySearchReq` · `Life` · `ListPage` · `Needs` · `NeedsAsk` · `NeedsAskRun` · `NeedsChoice` · `NeedsChoiceLook` · `NeedsChoiceRow` · `NeedsKind` · `NeedsNote` · `NeedsQuestion` · `NeedsQuestionOption` · `RowArchive` · `SearchHit` · `SearchScope` · `SessionActivity` · `SessionCan` · `SessionDot` · `SessionFace` · `TermOpen` · `Tone` · `Words`

错误码：`bad_args` · `failed` · `too_large`

#### `history-search-merge`

在各机器上搜索并合并结果。

接受 `args` · 可取消 · CLI：`ccm -- --history-search-merge` · 写入语义：只读（幂等，可安全重试）

请求参数 `HistorySearchMergeReq` · 响应 `Merged`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type HistorySearchMergeReq = { search: HistorySearchReq, };
type Merged = { 
/**
 * 各会话命中数（`hits` 条数 ＋ `moreHits`）之和。
 */
totalHits: number, 
/**
 * 任一行 `hitsTruncated`（每台机器都已按自己的 `limit` 截断）。
 */
truncated: boolean, 
/**
 * 各机器的会话行，按 `updatedAt` 倒序（同一时刻按机器顺序）。
 */
sessions: Array<MergedRow>, 
/**
 * 结果头下方的几句说明，已写好（两端原样显示）：已响应的机器上无法读取的会话记录份数之和（0 份不写）；
 * 其后是内容搜索不覆盖、只按标题搜索的各 agent 类型各一句（由各机器给出，去重，按先给出的机器的顺序）。
 */
notes: Array<string>, 
/**
 * 未响应的机器（其会话未被搜索）：机器 · 说明。
 */
down: Array<SearchDown>, 
/**
 * 结果头说明（搜索词 · 命中数 · 会话数；截断时附截断说明）：两端原样显示；所有机器都未响应时省略（未查询到不等于没有，两端不显示结果头）。
 */
summary?: string, 
/**
 * 一行都没有时的空状态说明：所有机器都未响应时为无法搜索的说明（未查询到不等于没有）；有响应但无命中时为无匹配的说明；有行时省略。
 * 两端原样显示，不再按 `sessions` 为空自行选择文字。
 */
empty?: string, };
type MergedRow = { 
/**
 * 响应这一行的机器（本机为字面量 `"<local>"`）。
 */
origin: Machine, 
/**
 * 这一行的项目目录能否在请求端打开：合并步骤（`face_core::search::merge`）只填默认值（`false`），本机后端合并完成后按响应机器补齐（`face_core::history_asks::reveal_of`）；
 * 手机核心合并的结果不读取该字段，不补齐。
 */
reveal: boolean, 
/**
 * 删除确认的正文：同上，合并步骤只填默认值（空），本机后端合并完成后补齐（`face_core::history_asks::delete_ask`）。
 */
deleteAsk: Words, 
/**
 * 「+N 处」标记的文字（还有未显示的命中时才有，`moreHits` 为 0 时省略）：由合并步骤写好，界面原样显示。
 */
moreText?: string | null, 
/**
 * 行尾的字段。
 */
atText: string, 
/**
 * 内容头部的一段。
 */
spanText: string, 
/**
 * 显示名称：改过的名称优先于该机器扫描出的标题（同历史列表对应行的 `label`）。
 */
label: string, 
/**
 * 星标（该机器的注解）。
 */
starred: boolean, 
/**
 * 隐藏字段（由该机器判定，与历史列表对应行使用同一条规则）；不隐藏时为 `null`。
 */
hidden: Hidden | null, 
/**
 * 菜单中的归档项（由该机器按该 agent 的归档接口写好，与历史列表对应行的 `archive` 相同）；该 agent 不支持归档时为 `null`（不显示该项）。
 */
archive: RowArchive | null, 
/**
 * 该会话的 agent 类型（线上的 kind）：恢复时按它启动。全文搜索只扫描记录树，因此都是记录树对应的 agent 类型。
 */
agent: AgentKind, sessionId: string, projectPath: string, projectName: string, jsonlPath: string, 
/**
 * 显示标题（ai-title / 首条 user 摘要 / sid 前 8 位之一）。
 */
title: string, 
/**
 * 记录文件最后修改时间（毫秒）。
 */
updatedAt: number, hits: Array<SearchHit>, 
/**
 * `hits` 之外这个会话还有几处命中。
 */
moreHits: number, 
/**
 * 本会话有命中因「全局 snippet 预算用完」被截掉。
 */
hitsTruncated: boolean, 
/**
 * 后台分叉会话。
 */
isBg: boolean, 
/**
 * 由该机器判定：该会话可执行的操作（与历史列表的行使用同一套规则）。
 */
can: Can, 
/**
 * 该机器当前对该会话的说明（同历史列表对应行的 `face`）。
 */
face: SessionFace, };
type SearchDown = { origin: Machine, said: string, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `Allow` · `AskEnd` · `AskKind` · `Can` · `CanClose` · `CanDelete` · `CanResume` · `CanSay` · `CanView` · `FactsClock` · `Hidden` · `HiddenBy` · `HistorySearchReq` · `Life` · `Machine` · `Needs` · `NeedsAsk` · `NeedsAskRun` · `NeedsChoice` · `NeedsChoiceLook` · `NeedsChoiceRow` · `NeedsKind` · `NeedsNote` · `NeedsQuestion` · `NeedsQuestionOption` · `RowArchive` · `SearchHit` · `SearchScope` · `SessionActivity` · `SessionCan` · `SessionDot` · `SessionFace` · `TermOpen` · `Tone` · `Words`

错误码：`bad_args` · `failed` · `too_large`

#### `history-run`

一个子运行的记录。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 接受 `view`（`rows[].record` 为 `record`） · CLI：`ccm -- --history-run` · 写入语义：只读（幂等，可安全重试）

请求参数 `HistoryRunReq` · 响应 `HistoryRun`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type HistoryRun = { 
/**
 * 读的是哪个子运行。
 */
run: string, 
/**
 * 那份子运行记录（不透明，给查看器整份打开用）。
 */
path: string, 
/**
 * 这一页里每一条进界面的记录。
 */
rows: Array<RunRow>, 
/**
 * 这一页从哪个字节起（行头）：往前再读一页拿它当 `before`；0 ⇒ 前面没有了。
 */
from: number, 
/**
 * 读到哪了（最后一个整行之后）。
 */
end: number, 
/**
 * 这一页没读到头（再从 `end` 读）。
 */
more: boolean, };
type HistoryRunReq = { 
/**
 * 父会话的记录路径（围栏照旧；越界 ⇒ `path_refused`）。
 */
parent: string, 
/**
 * 子运行标识（运行表里那一格）；与 `tool` 至少给一个，都给以它为准。
 */
run?: string, 
/**
 * 派出它的那次工具调用的 id。
 */
tool?: string, 
/**
 * 从这个字节起读（缺 ⇒ 0）；续读拿上一次的 `end`。
 */
from?: number | null, 
/**
 * 从尾巴读（在跑的那一个从底部读起）：回记录里最后一页；与 `from` 都给以它为准。
 */
tail?: boolean | null, 
/**
 * 往前再读一页：读到这个字节为止（拿上一页的 `from`）；给了就是往前读，与 `from` 都给以它为准。
 */
before?: number | null, };
type RunRow = { 
/**
 * 通用记录（同 [`RecordLine::record`]）。
 */
record: LineRecord, 
/**
 * 它的对账键（界面拿它撤那个子运行的活卡）；没有 ⇒ 这一格不出现。
 */
rid?: string, 
/**
 * 开着的插件读记录时给这一行附的格（同 `ReadRow::cells`）。
 */
cells?: Array<RecordCell>, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `AlertKind` · `Alt` · `Answer` · `AskOption` · `AskQuestion` · `Attachment` · `Block` · `CellState` · `ChildRunTag` · `Doc` · `Draw` · `Failed` · `FileClass` · `Inl` · `InlNode` · `LineDiff` · `LineDiffKind` · `LineDiffRow` · `LineRecord` · `MathBox` · `MathItem` · `MathPath` · `MdAlign` · `MdBlock` · `MdItem` · `MdNote` · `PlanTitle` · `RecordCell` · `ReplyError` · `ResultKind` · `SaidPart` · `Speaker` · `StepAsk` · `StepBody` · `StepResult` · `TaskEnd` · `TextFold` · `TitleBy` · `ToolCard` · `ToolStep` · `TranslateAt` · `TranslateCell` · `UnreadWhy` · `UserText` · `Words`

错误码：`bad_args` · `failed` · `not_found` · `path_refused` · `refused` · `too_large`

#### `history-record`

这条会话的记录还在不在。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --history-record` · 写入语义：只读（幂等，可安全重试）

请求参数 `HistoryRecordReq` · 响应 `RecordProbe`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type HistoryRecordReq = { 
/**
 * 会话 id。
 */
sid: string, 
/**
 * 这次 resume 要用的账号配置目录（缺 / `null` ⇒ 这台的家目录）。
 */
configDir?: string, };
type RecordProbe = { 
/**
 * 那条会话的记录在这台找得到（哪一家的都算）。
 */
present: boolean, 
/**
 * 找到 ⇒ 那份所在的记录根；找不到 ⇒ 查的那棵记录树的根。
 */
root: string, };
```

错误码：`bad_args`

#### `history-lines`

按行号取回一段。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 接受 `view`（`lines[].record` 为 `record`） · CLI：`ccm -- --history-lines` · 写入语义：只读（幂等，可安全重试）

请求参数 `HistoryLinesReq` · 响应 `HistoryLines`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type HistoryLines = { 
/**
 * 第一行的行号。
 */
from: number, 
/**
 * 下一段的起始行（始终 ＝ `from` ＋ 该段的可计行数）。
 */
next: number, 
/**
 * 已读到最后一个完整行之后。
 */
eof: boolean, 
/**
 * `[from, next)` 中最后一个可计行之后那个字节（一行都未返回时为 `from` 之前最后一个可计行之后）：续读点 ＝（路径 · 它 · `next`）。
 */
end: number, 
/**
 * `[from, next)` 中进入界面的行（不进入界面的仍占行号、不出现）。
 */
lines: Array<RecordLine>, };
type HistoryLinesReq = { 
/**
 * jsonl 路径（限定范围同 `history-read`）。
 */
path: string, 
/**
 * 第一行的行号（缺省为 0）。
 */
from?: number | null, 
/**
 * 可选的右端（半开区间）；缺省时到最后一个完整行为止。
 */
until?: number | null, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `AlertKind` · `Alt` · `Answer` · `AskOption` · `AskQuestion` · `Attachment` · `Block` · `CellState` · `ChildRunTag` · `Doc` · `Draw` · `Failed` · `FileClass` · `Inl` · `InlNode` · `LineDiff` · `LineDiffKind` · `LineDiffRow` · `LineRecord` · `MathBox` · `MathItem` · `MathPath` · `MdAlign` · `MdBlock` · `MdItem` · `MdNote` · `PlanTitle` · `RecordCell` · `RecordLine` · `ReplyError` · `ResultKind` · `SaidPart` · `Speaker` · `StepAsk` · `StepBody` · `StepResult` · `TaskEnd` · `TextFold` · `TitleBy` · `ToolCard` · `ToolStep` · `TranslateAt` · `TranslateCell` · `UnreadWhy` · `UserText` · `Words`

错误码：`bad_args` · `failed` · `oversized_line` · `refused`

#### `history-image`

按引用取回一张图。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --history-image` · 写入语义：只读（幂等，可安全重试）

请求参数 `HistoryImageReq` · 响应 `HistoryImage`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type HistoryImage = { 
/**
 * 图片类型（`image/png` …）。
 */
mediaType: string, 
/**
 * 图片字节，base64 编码（与记录中的该块相同）。
 */
data: string, };
type HistoryImageReq = { 
/**
 * jsonl 路径（围栏同 `history-read`）。
 */
path: string, 
/**
 * 那一行的起点字节（引用里的 `at`）。
 */
at: number, 
/**
 * 这一行里第几张（引用里的 `n`）。
 */
n: number, 
/**
 * 那一条记录的 `id`：起点上读出来的不是它 ⇒ `not_found`（记录被改写过也不给错的图）。
 */
id: string, };
```

错误码：`bad_args` · `failed` · `oversized_line` · `refused` · `not_found`

#### `prose-hl`

拉一段正文的代码高亮。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --prose-hl` · 写入语义：只读（幂等，可安全重试）

请求参数 `ProseHlReq` · 响应 `SegHl`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type HlCode = { lang: string | null, x: string, };
type ProseHlReq = { codes: Array<HlCode>, };
type SegHl = { hl: Array<Array<number>>, };
```

错误码：`bad_args` · `too_large`

#### `history-read`

按字节分页读一份会话。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 接受 `view`（`rows[]` 为 `read_row`，`rows[].record` 为 `record`） · CLI：`ccm -- --history-read` · 写入语义：只读（幂等，可安全重试）

请求参数 `HistoryReadReq` · 响应 `HistoryRead`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type HistoryRead = { 
/**
 * 该页中每个可计行一条（空白 / 纯 BOM 行不计入）。
 */
rows: Array<ReadRow>, 
/**
 * 下一页的起点（＝ `offset` ＋ 该页的原始字节数）。
 */
next: number, 
/**
 * 已到区间末尾（`until` 或读取时的文件长度）。
 */
eof: boolean, };
type HistoryReadReq = { 
/**
 * jsonl 路径（限定范围：记录树内）。
 */
path: string, 
/**
 * 起始字节（缺省为 0）。
 */
offset?: number | null, 
/**
 * 可选的右端（半开区间）；缺省时读到文件末尾。
 */
until?: number | null, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `AlertKind` · `Alt` · `Answer` · `AskOption` · `AskQuestion` · `Attachment` · `Block` · `CellState` · `ChildRunTag` · `Doc` · `Draw` · `Failed` · `FileClass` · `Inl` · `InlNode` · `LineDiff` · `LineDiffKind` · `LineDiffRow` · `LineRecord` · `MathBox` · `MathItem` · `MathPath` · `MdAlign` · `MdBlock` · `MdItem` · `MdNote` · `PlanTitle` · `ReadRow` · `RecordCell` · `ReplyError` · `ResultKind` · `SaidPart` · `Speaker` · `StepAsk` · `StepBody` · `StepResult` · `TaskEnd` · `TextFold` · `TitleBy` · `ToolCard` · `ToolStep` · `TranslateAt` · `TranslateCell` · `UnreadWhy` · `UserText` · `Words`

错误码：`bad_args` · `failed` · `oversized_line` · `refused`

#### `history-page`

按字节分页读，出记录行。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 接受 `view`（`lines[].record` 为 `record`） · CLI：`ccm -- --history-page` · 写入语义：只读（幂等，可安全重试）

请求参数 `HistoryPageReq` · 响应 `HistoryPage`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type HistoryPage = { 
/**
 * 只装进界面的记录行（第 k 个可计行 ＝ `seq + k`）。
 */
lines: Array<RecordLine>, 
/**
 * 同 `history-read`。
 */
next: number, 
/**
 * 下一页第一行的行号。
 */
nextSeq: number, 
/**
 * 同 `history-read`。
 */
eof: boolean, };
type HistoryPageReq = { 
/**
 * jsonl 路径（围栏同 `history-read`）。
 */
path: string, 
/**
 * 从这个字节起（缺 ⇒ 0）。
 */
offset?: number | null, 
/**
 * 可选右端（半开区间）。
 */
until?: number | null, 
/**
 * `offset` 那一行的行号（缺 ⇒ 0）；续页交上一页的 `nextSeq`。
 */
seq?: number | null, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `AlertKind` · `Alt` · `Answer` · `AskOption` · `AskQuestion` · `Attachment` · `Block` · `CellState` · `ChildRunTag` · `Doc` · `Draw` · `Failed` · `FileClass` · `Inl` · `InlNode` · `LineDiff` · `LineDiffKind` · `LineDiffRow` · `LineRecord` · `MathBox` · `MathItem` · `MathPath` · `MdAlign` · `MdBlock` · `MdItem` · `MdNote` · `PlanTitle` · `RecordCell` · `RecordLine` · `ReplyError` · `ResultKind` · `SaidPart` · `Speaker` · `StepAsk` · `StepBody` · `StepResult` · `TaskEnd` · `TextFold` · `TitleBy` · `ToolCard` · `ToolStep` · `TranslateAt` · `TranslateCell` · `UnreadWhy` · `UserText` · `Words`

错误码：`bad_args` · `failed` · `oversized_line` · `refused`

#### `history-turns`

一轮的摘要。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --history-turns` · 写入语义：只读（幂等，可安全重试）

请求参数 `HistoryTurnsReq` · 响应 `HistoryTurns`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type FoldFail = { uuid: string, tool: string | null, line: number, };
type FoldSegment = { 
/**
 * 这一段跟在哪一条后面：这一轮你那句，或露着的某一条（uuid）。一段只有一个 `after`，界面按它认段。
 */
after: string, 
/**
 * `after` 那一条的行号（界面按它与 `untilLine` 在骨架账本里取这一段的那几行）。
 */
afterLine: number, 
/**
 * 那一行的字（后端写好，界面按语气排版、段间加分隔）。
 */
parts: Array<TurnPart>, 
/**
 * 那一行右端那一截。
 */
span: TurnSpan, 
/**
 * 这一段管到哪一条为止（不含）：段后面紧跟的那一条 —— 这一轮下一条露着的，或下一轮你那句（那一轮在不在主线上都一样：
 * 回退掉的那一轮不归上一轮的段）。只有最后一轮的尾巴那一段没有（到记录尾）。哪张卡归哪段两端照 `ids` 查；
 * 两头的行号（`after_line` · `until_line`）给骨架账本取这一段收着的那几行。
 */
until: string | null, 
/**
 * `until` 那一条的行号（没有 ⇒ 没有）。
 */
untilLine: number | null, 
/**
 * 此刻：只有还没收尾的那一轮的尾巴那一段会是在跑 / 在等你（[`dress_live`]）。
 */
phase: TurnPhase, 
/**
 * 这一段里第一处失败落在哪（「跳到第一处失败」照它走，界面不自己找）；这一段没有失败 ⇒ 没有。
 */
firstFail: FoldFail | null, 
/**
 * 这一段收着的那几条记录画成的卡上的 id（文件序；露着的两头不在里面；没有自己 id 的记录照记录页按起点合成，
 * [`crate::agents::line_id`]）：哪张卡归哪一段只在这里算一次，
 * 两端照它查表（卡的记录 id 在哪一段里就归哪一段），不顺着流走 `after` → `until`。主线外的记录不在任何一段里：
 * 回退从你那一句起，那一句开的那几轮整轮不出（冷扫按主线外清单滤），上一轮的段停在它之前（`until`）。
 */
ids: Array<string>, };
type HistoryTurns = { 
/**
 * 起点字节（＝ 请求的 `from`；问的是 `cover` ⇒ 包着它的那一轮的 `at`）。
 */
from: number, 
/**
 * 这一页管到哪个字节（有下一页 ⇒ ＝ `next`；最后一页 ⇒ 最后一个完整行的末字节，残尾不计）。
 */
end: number, 
/**
 * 下一页从哪个字节起（＝ 下一页第一轮的 `at`）；没有下一页 ⇒ `null`。
 */
next: number | null, 
/**
 * 这一段里的每一轮，文件序；`startText` 是看的那一台钟上的 `HH:MM`（界面照抄；解不出 ⇒ 空串）。
 */
turns: Array<TurnRow>, 
/**
 * 答出这一页那一刻（答的那一台的钟，毫秒）：`history-turns` 答那一下盖；本机后端把别台的这一页转回来那一下照它把过程行右端那一截
 * （`folds[].span`）换成本机起点、去掉它（`cmd_wire::frame::received_turns`）⇒ 别台的那一页经本机后端拿到的不带；本机自己答的带本机那一刻
 * （与本机钟同一个，界面不读它）；直连那台的一端照它换。
 */
sentAt?: number, };
type HistoryTurnsReq = { 
/**
 * jsonl 路径（围栏同 `history-read`）。
 */
path: string, 
/**
 * 从这个字节起扫（缺 ⇒ 0；续取传还在跑的那一轮的 `at`）。
 */
from?: number | null, 
/**
 * 任一字节：从包着它的那一轮起（只拉了记录后半截的一端拿已拉到的最上面那一行问）；与 `from` 都给以它为准。
 */
cover?: number | null, 
/**
 * 只出开头在这个字节之前的轮（缺 ⇒ 到文件尾）；截在这里 ⇒ 没有下一页、`end` ＝ 它。
 */
to?: number | null, 
/**
 * 可选：一页最多几轮（一页另有字节上限 `REPLY_PAGE_BYTES`，先到哪个算哪个）。
 */
limit?: number | null, };
type TurnPart = { text: string, tone: Tone, };
type TurnPhase = "idle" | "running" | "awaiting";
type TurnRow = { 
/**
 * 这一轮开头那一行（你说的那句）的字节位置 ⇒ 下次从这里接着取；这一轮的范围到下一轮的 `at`（最后一轮到文件尾）。
 */
at: number, 
/**
 * 你那句的行号（与实时行的 `seq` 同一个空间；跳过去时按它物化）。
 */
line: number, 
/**
 * 你那句的 uuid（跳过去时按它找卡）。
 */
uuid: string, 
/**
 * 起：你那句的时刻；止：这一轮最后一条主线记录的时刻（还没有回应 ⇒ 同起）。
 */
start: string, end: string, 
/**
 * 起在看的那一台钟上的钟面 `HH:MM`（答 `history-turns` 那一下按请求的时区写，[`TurnRow::stamp`]；解不出 ⇒ 空串）。界面照抄、不换算。
 */
startText: string, 
/**
 * 你那句的第一行（≤ [`SAID_MAX`] 字）。
 */
said: string, 
/**
 * 整轮合计：工具调用几次（派 agent 不算）· 思考几段 · 派出几个 agent · 后台任务通知几条（交回过的子 agent 的收场通知不算）·
 * API 重试几次（另一会话 / 子 agent 来话几段只写进过程段那一行）。
 */
tools: number, thinking: number, agents: number, background: number, retries: number, 
/**
 * 露着的那几条（uuid，文件序）：带正文的 assistant 记录（中间说的话与结论）＋ 停下这一轮的那一条中断标记 / 报错卡。
 */
shown: Array<string>, 
/**
 * 回复头三行（≤ [`REPLY_MAX`] 字）：最后一次工具调用之后的结论正文的开头；没有结论 ⇒ 空串。
 */
reply: string, 
/**
 * 这一轮收尾了：后面又有你的一句，或 Claude 说完了（`end_turn`），或你中断了它。
 */
done: boolean, 
/**
 * 此刻：没在跑（收尾了 / 没有活进程）· 在跑 · 在等你（[`dress_live`] 按这台的会话事实现判）。
 */
phase: TurnPhase, 
/**
 * 过程段（文件序）：一段一行，界面把那一行插在 `after` 那张卡后面、把这一段的卡收进去。空 ⇒ 这一轮什么都不折。
 */
folds: Array<FoldSegment>, 
/**
 * 轮条上这一轮的悬停头（「轮 n · 钟面 · 工具 ×k」，n ＝ 这份记录里第几轮；答 `history-turns` 那一下 [`TurnRow::tip`] 写，扫描那一层不写）。界面照抄。
 */
tipText?: string, };
type TurnSpan = { text: string, from: number | null, to: number | null, };
```

用到的共用类型（见文末「共用类型」）：`Tone`

错误码：`bad_args` · `failed` · `too_large`

#### `sessions-needs`

本机上需手动处理的会话清单。

不接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --sessions-needs` · 写入语义：只读（幂等，可安全重试）

请求参数 `SessionsNeedsReq` · 响应 `NeedsList`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type AskEndRow = { sid: string, end: AskEnd, };
type NeedsList = { 
/**
 * 依次为：当前存活、该机器报告正在等待用户的会话 · 计划中需要用户查看的节点 · 会话外的项（需登录的账号 · MCP · 权限过宽的本产品密钥文件）；一项都没有时为空。
 */
items: Array<NeedsItem>, 
/**
 * 上一条请求已结束的会话（每个会话只保留最近一次，该会话再挂上一条请求时即清除），按会话 id 排序。
 */
ended: Array<AskEndRow>, 
/**
 * 会话外的部分无法读取（账号库列表存在但无法解析）时为说明；此时不列出该部分（空列表看起来像「没有事项」）。可以读取时省略。
 */
manualUnreadable?: Words, 
/**
 * 该机器生成这份响应的时刻（该机器的时钟，毫秒）：会话项的已等待时长据此与 `needs.sinceMs` 计算。无法确定时省略。
 */
sentAt?: number, };
type SessionsNeedsReq = Record<symbol, never>;
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `AskEnd` · `AskKind` · `Hidden` · `HiddenBy` · `LoginStartReq` · `ManualFix` · `ManualItem` · `Needs` · `NeedsAsk` · `NeedsAskRun` · `NeedsCell` · `NeedsChoice` · `NeedsChoiceLook` · `NeedsChoiceRow` · `NeedsClock` · `NeedsItem` · `NeedsKind` · `NeedsNote` · `NeedsQuestion` · `NeedsQuestionOption` · `NeedsRow` · `Tone` · `Words`

错误码：`bad_args`

#### `sessions-needs-merge`

向各机器查询需手动处理的会话，合并为一个排序。

接受 `args` · 可取消 · CLI：`ccm -- --sessions-needs-merge` · 写入语义：只读（幂等，可安全重试）

请求参数 `NeedsMergeReq` · 响应 `NeedsMerged`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type NeedsAt = { origin: Machine, item: NeedsItem, 
/**
 * 该机器生成这份响应的时刻（该机器的 `sessions-needs.sentAt`）；无法确定时省略。
 */
sentAt?: number, };
type NeedsColumn = { items: Array<NeedsAt>, total: number, head: Words, sure: boolean, };
type NeedsDown = { origin: Machine, said: string, detail: string, };
type NeedsEnded = { origin: Machine, sid: string, end: AskEnd, };
type NeedsMergeReq = Record<symbol, never>;
type NeedsMerged = { 
/**
 * 待处理请求：挂起、当前可以在界面中处理的会话（有 `needs.ask`）。标题说明：精确时为「待处理请求 n」，不精确时为「待处理请求」。
 */
asks: NeedsColumn, 
/**
 * 需手动：界面无法处理的会话 · 计划中需查看的节点 · 会话外的项。标题说明：精确时为「需手动 n」，不精确时为「需手动」。
 */
manual: NeedsColumn, unreadable: Array<NeedsUnreadable>, down: Array<NeedsDown>, 
/**
 * 已响应的各机器的 `ended` 条目（上一条请求如何结束），附带机器：聊天屏的该区块按本机对应条目显示。
 */
ended: Array<NeedsEnded>, 
/**
 * 窗口标题：非零的列为「cc-monitor · 待处理请求 n · 需手动 m」（待处理请求在前，为零的列不显示）；都为 0 时为「cc-monitor」。
 */
windowTitle: Words, };
type NeedsUnreadable = { origin: Machine, said: Words, line: Words, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `AskEnd` · `AskKind` · `Hidden` · `HiddenBy` · `LoginStartReq` · `Machine` · `ManualFix` · `ManualItem` · `Needs` · `NeedsAsk` · `NeedsAskRun` · `NeedsCell` · `NeedsChoice` · `NeedsChoiceLook` · `NeedsChoiceRow` · `NeedsClock` · `NeedsItem` · `NeedsKind` · `NeedsNote` · `NeedsQuestion` · `NeedsQuestionOption` · `NeedsRow` · `Tone` · `Words`

错误码：`bad_args`

#### `needs-ask`

待处理请求的 hook 挂起一条请求并等待回答（供 hook 客户端 `--answer-hook` 使用；本连接断开时移除）。

接受 `args` · 在连接内直接完成 · 仅在流上可用 · 写入语义：动作（不自动重试）

请求参数 `AskReq` · 响应 `AskReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type AskReply = { decision: unknown, };
type AskReq = { agent: AgentKind, hook: unknown, 
/**
 * 经环境来的那一发（换了启动器那一支，子进程也继承得到）里发问那个进程的 pid：常驻照它认是不是 ccm 起的那一个会话
 * （[`hook::vouched`]）。不是经环境来的 ⇒ 不带。
 */
asker?: number, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind`

错误码：`bad_args`

#### `needs-answer`

回答一条挂起的待处理请求（`needs.ask`）：第一个答案生效，其余返回「别处已答」（`gone` ＋ 说明）。

接受 `args` · 可取消 · 仅在流上可用 · 写入语义：条件写入（请求参数 `ask` 携带从所属机器读到的版本标识，不一致时返回 `stale` 等错误码）

请求参数 `AnswerReq` · 响应 `Answered`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type AnswerReq = { 
/**
 * 会话 id。
 */
sid: string, 
/**
 * `needs.ask.id`。
 */
ask: string, 
/**
 * `needs.ask.choices[].id`。
 */
choice: string, 
/**
 * 可缺省：附言（选项 `note` 为 required 时必须提供）。
 */
note?: string | null, 
/**
 * 提问那一种选择 `answer` 时必须提供：题目 id ⇒ 该题的答案，每题都要回答、单选题至多一项。
 */
picks?: { [key in string]: AskPick } | null, };
type AnswerResult = "answered" | "gone";
type Answered = { result: AnswerResult, 
/**
 * `gone` 时写好的说明（已有人答过 · 已在终端答过或已关闭 · 自动代答的说明）；`answered` 时不经线上传输。
 */
said?: Words, };
type AskPick = { 
/**
 * 选项 id（`needs.ask.questions[].options[].id`）；缺省表示未选。
 */
options?: Array<string>, 
/**
 * 自由文本；缺省 / 空白表示未填写。
 */
text?: string | null, };
```

用到的共用类型（见文末「共用类型」）：`Words`

错误码：`bad_args` · `not_found` · `bad_choice` · `note_required` · `not_seen` · `unsure` · `twin` · `unknown_queue`

#### `history-facts`

会话事实。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 接受 `view`（整个响应为 `facts`） · CLI：`ccm -- --history-facts` · 写入语义：只读（幂等，可安全重试）

请求参数 `HistoryFactsReq` · 响应 `FactsReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type AutoChoice = { min: number, text: Words, };
type FactsAfter = { children?: number, notices?: number, touchedFiles?: number, };
type FactsBackground = { 
/**
 * 「后台任务运行中 · make test-all · 12m」；命令拿不到 ⇒ 「后台任务运行中」。手机与 CLI 照抄、按节拍重问。
 */
text: Words, 
/**
 * 同一句、时长那一截留 `{dur}`：`{text, from}`，桌面填 现在 − `from`（`duration-format.ts::fmtDur`，与 `copy_core::short_duration` 对同一份金样）。
 * 命令或起始时刻拿不到 ⇒ `null`。
 */
clock: FactsClock | null, 
/**
 * 命令那一格（「make test-all」·「python train.py 等 2 条」）；拿不到 ⇒ `null`。
 */
what: Words | null, 
/**
 * 还在跑的后台命令几条（这一次进程起来之后起的；记录里一条都对不上 ⇒ 0）。
 */
count: number, 
/**
 * 语气（恒 `busy`）。
 */
tone: Tone, };
type FactsByPath = { 
/**
 * jsonl 路径（围栏同 `history-read`）。
 */
path: string, 
/**
 * 只要 `children` · `notices` · `touchedFiles` 每张的至多几项（1 起）；给了它或 `after` ⇒ 回包带 `pages`。
 */
limit?: number, 
/**
 * 各张从哪起（原样交回上一页 `pages.<那张>.next`；缺的那张从 0 起）。
 */
after?: FactsAfter, };
type FactsBySid = { 
/**
 * 会话 id（那台按它在自己的记录树里找，同 `session-commands`）。
 */
sid: string, 
/**
 * 同 [`FactsByPath::limit`]。
 */
limit?: number, 
/**
 * 同 [`FactsByPath::after`]。
 */
after?: FactsAfter, };
type FactsPages = { children: ListPage, notices: ListPage, touchedFiles: ListPage, };
type FactsReply = { 
/**
 * 按 sid 找到的那份记录（全路径）；按路径问的 ⇒ 缺。
 */
path?: string, 
/**
 * 问的带了 `limit` 或 `after` ⇒ `children` · `notices` · `touchedFiles` 是切过的那一页，这一格说各张整张几项、怎么续；没带 ⇒ 缺（三张整份）。
 */
pages?: FactsPages, 
/**
 * 写类工具碰过的文件（原样，可能相对 / Windows 路径），近因序：最近碰的在末尾。
 */
touchedFiles: Array<string>, 
/**
 * 监控板 peek 那一格「改过的文件 N」（跟着 `touched_files` 写好，界面照抄）；一个都没碰过 ⇒ `null`。
 */
touchedText?: string, 
/**
 * 最后一条带有效 usage 的 assistant 记录；一条都没有 ⇒ `null`。
 */
usage: UsageFact | null, 
/**
 * `usage.model` 写给人看的名字（那一家的模型那一处给：起会话面 `LaunchFace::model_text`）；没有 usage · 认不出是哪一家 · 这一家认不出这个值 ⇒ `null`
 * （界面照抄，不自己拼）。每次现给，不累加。
 */
modelText: Words | null, 
/**
 * 此刻是换模型清单里哪一项（原值，抽屉勾它）：终端没了时记下的那一项；否则那一家把 `usage.model` 认成清单里唯一对得上的那一项
 * （起会话面 `LaunchFace::model_pick`）；认不出 · 对上不止一项 ⇒ `null`。每次现给，不进续算表。
 */
modelPick: string | null, 
/**
 * 会话的项目目录（会话起在哪个目录）：适配层读记录开头给（`agents::project_dir_among`），读到即锁定；
 * 开头里还没有 ⇒ `null`，下一次再读。与会话宣告那一帧的 `project_dir` 同一个函数。
 */
projectDir: string | null, 
/**
 * `project_dir` 的显示形：那台按自己的家目录写好的 `~/…`（`platform::paths::home_short`，写法同 `AccountRow.configDirShown`），
 * 两端显示目录照抄它、不自己缩；项目目录还没读到 ⇒ 不出现。每次现给，不累加。
 */
cwdShown?: Words, 
/**
 * 项目名：`project_dir` 的最后一段（`plain_path_core::last_segment`，与历史清单 · 搜索行同一个函数，`/` 与 `\` 都认），
 * 与 `cwdShown` 同一处写；两端照摆、不自己切路径。项目目录还没读到 ⇒ 不出现。每次现给，不累加。
 */
projectName?: string, 
/**
 * 这份记录是哪一家的（线上的 kind，适配层按记录认：`agents::record_kind_of`）；认不出 ⇒ `null`（界面要分家的那几项灰着，不落哪一家）。
 */
agent: AgentKind | null, 
/**
 * 此刻持着这条会话的活进程 pid（`accounts_query::session_holders`：照那一家声明的判活方式查），升序；不累加，每次现查。
 * 不止一个 ⇒ 同一条会话有几个进程在同时写。判不了 ⇒ 空。
 */
writers: Array<number>, 
/**
 * 不止一个进程在写时那一句（[`writers_line`]，跟着 `writers` 现给；界面照摆）；一个或没有 ⇒ 不出现。
 */
writersLine?: Words, 
/**
 * 分叉来的那一句（[`forked_line`]：「分叉自「父会话的名字」」，出口那一下照父会话那份记录起名；悬停卡照摆）；不是分叉来的 ⇒ 不出现。
 */
forkedLine?: Words, 
/**
 * 这条会话在哪：「<目录> · <机器>」那一句（[`where_line`]，与终端页头同一句；机器照看的这一端对那台的称呼，信封 `called`；界面照摆）。
 * 没交称呼 ⇒ 只目录；目录还没读到 ⇒ 只名字；两样都没有 ⇒ 不出现。
 */
whereLine?: Words, 
/**
 * 还没有结果的工具调用（文件序，正在跑 / 在等批准的那几步）。
 */
pending: Array<PendingCall>, 
/**
 * 最后一段正文的头一行（悬停卡「它最后一句」）。
 */
lastSay: LastSay | null, 
/**
 * 一串一串的 API 重试与结局（按首条的 `uuid`，文件序）；最后一串可能还没有下文（`retrying`）。出口那一下照 [`SessionFacts::retry_log`] 写（[`settle_retries`]）。
 */
retries: Array<RetryRun>, 
/**
 * 一组一组相邻的收场通知（按首条的记录 id，文件序）：哪几条并一组 · 哪几条交回过、不露 · 写好的组头。出口那一下算（[`settle_notices`]）。
 */
notices: Array<NoticeRun>, 
/**
 * 此刻的许可档（最后一条许可档记录写的那一档，原样）；没有 ⇒ `null`。
 */
permissionMode: string | null, 
/**
 * 同一档写给人看的那一句（那一家的权限档那一处给：起会话面 `PermissionFace::text_of`，切档回包的 `modeText` 同一处）；
 * 没有档 · 认不出是哪一家 · 这一家认不出这一档 ⇒ `null`（界面照抄，不自己拼）。每次现给，不累加。
 */
permissionModeText: Words | null, 
/**
 * 全会话用量（按请求去重）；一条带用量的回复都没有 ⇒ `null`。
 */
tokens: TokenUse | null, 
/**
 * **后台任务运行中**：那台说一轮停了、后台命令还在跑 ⇒ 状态一句（不累加，每次现查）。不是这一态 ⇒ `null`。
 */
background: FactsBackground | null, 
/**
 * **无人答时自动答**：会话注解里那一格设的几分钟（`control::sessions::asks` 判只管提问）；关 ⇒ `null`。不累加，每次现读。
 */
autoAnswer: number | null, 
/**
 * 那一格可选的几档（档位与字一起，`control::sessions::asks::auto_choices` 写；此刻那一格不在几档里 ⇒ 多列一项）。菜单照列，勾在 `min == autoAnswer` 那一项。
 * 不累加，每次现给。
 */
autoAnswerChoices: Array<AutoChoice>, 
/**
 * 上一条请求怎么收的场（[`cmd_wire::sessions::asks::needs::AskEnd`]：写好的那一句 · 留不留着；这条会话再挂上一条请求那一下就清掉）；没有 ⇒ `null`。不累加，每次现查。
 */
askEnd: AskEnd | null, 
/**
 * 这个会话里那一家说有毛病的 MCP 服务器（要登录 · 断开 · 还在连），按名字排；没列的不等于连上了。
 */
mcp: Array<McpTrouble>, 
/**
 * 由谁启动（会话血缘里它的主会话）；不是谁起的 ⇒ `null`。不累加，每次现查。
 */
startedBy: Kin | null, 
/**
 * 它起的子会话（按起的先后）；不累加，每次现查。
 */
children: Array<Kin>, 
/**
 * 由谁启动那一句（「由「X」启动」，[`set_kin`] 写）；不是谁起的 ⇒ `null`。
 */
startedByText: Words | null, 
/**
 * 子会话那一句（「子会话 N」，[`set_kin`] 写）；一个都没有 ⇒ `null`。
 */
childrenText: Words | null, };
type HistoryFactsReq = FactsByPath | FactsBySid;
type Kin = { sid: string, title: string, 
/**
 * 此刻这条会话的整份脸。
 */
face: SessionFace, 
/**
 * 隐藏那一格；不隐藏 ⇒ `null`（格恒在）。
 */
hidden: Hidden | null, };
type LastSay = { text: string, 
/**
 * 那条记录的 `timestamp` 原样；没有 ⇒ `null`。
 */
at: string | null, 
/**
 * `at` 的毫秒（同 [`PendingCall::at_ms`]：「完成多久前」交那一个读口走字）。
 */
atMs: number | null, };
type McpStatus = "needsLogin" | "failed" | "pending" | "disabled" | "unknown";
type McpTrouble = { name: string, 
/**
 * `needsLogin` · `failed` · `pending`（[`crate::agents::McpStatus`] 的这三种）。
 */
status: McpStatus, 
/**
 * 断开时那一家写的原话（复制详情用，不当句子显示）；别的 ⇒ `null`。
 */
detail: string | null, 
/**
 * 说它的那条记录的 `timestamp` 原样；没有 ⇒ `null`。
 */
at: string | null, };
type NoticeRun = { 
/**
 * 这一组首条那条记录的 id（界面那一张就挂在它上面）。
 */
id: string, 
/**
 * 这一组的几条（记录 id，文件序，含首条）。
 */
members: Array<string>, 
/**
 * 其中不露的那几条：同一个子运行已经交回了（以交回为准）。
 */
hidden: Array<string>, 
/**
 * 露着不止一条 ⇒ 写好的组头（几条 · 时段 · 失败几条）；只露一条 · 一条都不露 ⇒ `null`（露着的那一条照它自己那一行）。
 */
head: Words | null, 
/**
 * 露着的那几条里有失败的。
 */
failed: boolean, };
type PendingCall = { 
/**
 * 工具调用 id（等它的 `tool_result` 来摘）。
 */
id: string, 
/**
 * 工具名原样。
 */
name: string, 
/**
 * 主参数一行（那一家的「工具 → 主参数」表；提问取第一问）；没登记 / 入参里没有 ⇒ `null`。
 */
what: string | null, 
/**
 * 那条记录的 `timestamp` 原样（从何时起在跑）；没有 ⇒ `null`。
 */
at: string | null, 
/**
 * `at` 的毫秒（自 1970）：出口算「已经跑了多久」只用这一格（交那一个读口走字），不自己解析 `at`；解不出 ⇒ `null`。
 */
atMs: number | null, 
/**
 * 这一步此刻的样子（[`settle_pending`] 每次现判，不累加）。
 */
state: StepWait, 
/**
 * `state` 是 `unclear` 时为什么判不了；别的 ⇒ `null`。
 */
why: UnclearWhy | null, 
/**
 * 过程那一行右侧那一句（状态不明 ⇒「状态不明」；在跑 · 在等你 ⇒ `null`，在等你那一格出口写已等多久）。
 */
text: Words | null, 
/**
 * 状态不明时那一行悬停说的为什么（照 `why` 写好）；别的 ⇒ `null`。
 */
whyText: Words | null, };
type RetryOutcome = "retrying" | "recovered" | "failed" | "interrupted";
type RetryRun = { 
/**
 * 这一串首条重试记录的 `uuid`（界面那条细条就挂在它上面）。
 */
id: string, outcome: RetryOutcome, 
/**
 * 照结局写好的那一整句（出口那一下照看的那一台的时区写，[`settle_retries`]；界面照摆）：
 * 还在重试 ⇒ 细条那一行（「{原因} · 重试 a/b · {首条钟面} 起」）· 接上了 / 中断了 ⇒ 变淡那一行（「… 重试 ×a 后恢复 / 中断 · {末条钟面}」）·
 * 没接上 ⇒ 细条收起、紧跟着的报错卡那一行下一步（「重试 a/b 后停止 · …」，没次数 ⇒ 只那半句）。
 */
text: string, };
type StepWait = "running" | "awaiting" | "unclear";
type TokenUse = { input: number, output: number, 
/**
 * 写好的串（输入 · 输出 · 读缓存 · 写缓存）。
 */
text: Words, };
type UnclearWhy = "noWriter" | "untracked";
type UsageFact = { model: string | null, 
/**
 * 上下文上限（tokens），恒 ≥ `peak_prompt_tokens` ⇒ 百分比不会超过 100。
 */
limit: number, 
/**
 * 最新一轮占上限的百分比（四舍五入，0–100）；上限判不出（`assumed`）⇒ `null`。
 */
percent: number | null, 
/**
 * 上下文那一格的字：上限判得出写百分比（`35%`），判不出只写用了多少（`350k`）。
 */
contextText: Words, 
/**
 * 那一格的语气：到了 [`CONTEXT_WARN_AT`] ⇒ `warn`，否则 `plain`（判不出上限 ⇒ 恒 `plain`）。
 */
contextTone: Tone, 
/**
 * 最新一轮用了多少（`350k`）。
 */
promptTokensText: Words, 
/**
 * 上限（`1M`）。
 */
limitText: Words, 
/**
 * 上限从哪来的字（中转请求 · 设置 · 模型名 · 用量超过 200k）；判不出 ⇒ `null`。
 */
limitFromText: Words | null, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `Allow` · `AskEnd` · `AskKind` · `CanClose` · `CanSay` · `CanView` · `FactsClock` · `Hidden` · `HiddenBy` · `Life` · `ListPage` · `Needs` · `NeedsAsk` · `NeedsAskRun` · `NeedsChoice` · `NeedsChoiceLook` · `NeedsChoiceRow` · `NeedsKind` · `NeedsNote` · `NeedsQuestion` · `NeedsQuestionOption` · `SessionActivity` · `SessionCan` · `SessionDot` · `SessionFace` · `TermOpen` · `Tone` · `Words`

错误码：`bad_args` · `failed` · `too_large` · `no_such_session`

#### `history-branch`

主线外清单。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --history-branch` · 写入语义：只读（幂等，可安全重试）

请求参数 `BranchReq` · 响应 `Branch`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type Branch = { 
/**
 * 回退掉的那几条记录的 `id`（只含进界面的；文件序），这一页是清单里从 `from` 起的那几条；这一家的记录没有链 ⇒ 恒空。
 */
off: Array<string>, 
/**
 * 段首落在这一页里的段（同 `session_branch.runs`：`at` 是整份清单里的下标，`n` 是整段、可越过页尾）。
 */
runs: Array<BranchRun>, 
/**
 * 清单从头到这一页末（前 `from + off.len()` 条）的摘要（同 `session_branch.sum` 那一算，[`crate::wire::branch_sum`]）：
 * 一页页拿到这里的那一端手上就是这一截，接实时帧时照它对得上。
 */
sum: string, 
/**
 * 最后一个完整行的末字节（之后的由实时帧 `session_branch` 接着说）。
 */
end: number, 
/**
 * 下一页从清单第几条起；没有下一页 ⇒ `null`。
 */
next: number | null, };
type BranchReq = { 
/**
 * jsonl 路径（围栏同 `history-read`）。
 */
path: string, 
/**
 * 从清单第几条起（缺 ⇒ 0；下一页传 `next`）。
 */
from?: number | null, 
/**
 * 可选：一页最多几条（一页另有字节上限 `REPLY_PAGE_BYTES`，先到哪个算哪个）。
 */
limit?: number | null, };
type BranchRun = { 
/**
 * 段首在完整列表中的位置（从 0 开始）。
 */
at: number, 
/**
 * 段内记录数。
 */
n: number, 
/**
 * 框标题文本（已生成）。
 */
said: Words, };
```

用到的共用类型（见文末「共用类型」）：`Words`

错误码：`bad_args` · `failed`

#### `history-find`

会话内查找。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --history-find` · 写入语义：只读（幂等，可安全重试）

请求参数 `HistoryFindReq` · 响应 `HistoryFind`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type FindHit = { 
/**
 * 命中的那条记录的 uuid（界面按它找卡）。
 */
uuid: string, 
/**
 * 它的行号（与实时行的 `seq` 同一个空间；界面按它物化那一段）。
 */
line: number, 
/**
 * 片段三段（同全局搜索的 `Hit`）。
 */
before: string, matched: string, after: string, 
/**
 * 第几轮（这条之前含它人说过几句；第一句之前 ＝ 0）。
 */
turn: number, 
/**
 * 命中行头一行（谁 · 第几轮 · 时刻，按问的范围写好）：出口那一下添（[`with_hit_text`]），界面照抄。
 */
meta: string, 
/**
 * 它收在哪次工具调用的那一块里（调用 id；工具结果流里不自己成卡）；落在自己那张卡上 ⇒ 缺。
 */
tool?: string, };
type HistoryFind = { 
/**
 * 全量命中数（≥ 条数；大于 ⇒ 被上限砍过）。
 */
total: number, 
/**
 * 这一页的命中，文件序；只搜流里画的那几张卡（自动写的应答不搜）。
 */
hits: Array<FindHit>, 
/**
 * 结果头那一句，照「这一页之后已交多少 · 全量多少 · 搜的哪一类」写好（界面照摆）：零条 ⇒ 无匹配（只搜用户时说「仅用户」）；
 * 全量大于已交 ⇒「前 n · 共 total」；否则「匹配 n」。
 */
head: string, 
/**
 * 只搜用户、零条 ⇒ 结果头旁给一颗［搜全部］。
 */
widen: boolean, };
type HistoryFindReq = { 
/**
 * jsonl 路径（围栏同 `history-read`）。
 */
path: string, 
/**
 * 查询串（原样；以 `--` 起头也照样是查询，不是选项）。
 */
query: string, 
/**
 * 工具结果也搜（缺 ⇒ 不搜）。
 */
include_tools?: boolean, 
/**
 * 只留谁说的，同 `history-search` 同名同义（`user` 时工具内容不搜）。
 */
scope?: SearchScope, 
/**
 * 最多列几条（缺 ⇒ 500，封顶 2000）。
 */
limit?: number | null, 
/**
 * 跳过前几条（续下一页；缺 ⇒ 0）。
 */
skip?: number | null, };
```

用到的共用类型（见文末「共用类型」）：`SearchScope`

错误码：`bad_args` · `failed` · `too_large`

#### `history-index`

会话骨架索引。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --history-index` · 写入语义：只读（幂等，可安全重试）

请求参数 `HistoryIndexReq` · 响应 `HistoryIndex`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type HistoryIndex = { 
/**
 * 起点字节。
 */
from: number, 
/**
 * 这一页最后一行的末字节 ＝ 下一次续传该带的 `offset`（最后一页 ⇒ 最后一个完整行的末字节）。
 */
end: number, 
/**
 * 下一页从哪个字节起（＝ 下一页第一行的起点）；没有下一页 ⇒ `null`。
 */
next: number | null, 
/**
 * 行数（每一列都这么长）。
 */
count: number, 
/**
 * 本份里出现过的记录类（`t` 列的号从 1 起指它）。
 */
classes: Array<RecordClass>, 
/**
 * 本份里出现过的画法（`dr` 列的号从 1 起指它；不画 ⇒ 0）。
 */
draws: Array<Draw>, o: Array<number>, n: Array<number>, t: Array<number>, dr: Array<number>, fd: Array<number>, body: IndexBody, 
/**
 * 人说的那几行（行号差）。
 */
hu: Array<number>, inputs: IndexInputs, };
type HistoryIndexReq = { 
/**
 * jsonl 路径（围栏同 `history-read`）。
 */
path: string, 
/**
 * 从哪个字节起（缺 ⇒ 0；续传带上次的 `end`）。
 */
offset?: number | null, 
/**
 * 可选：只收起点 `< until` 的行。
 */
until?: number | null, 
/**
 * 可选：一页最多几行（一页另有字节上限 `REPLY_PAGE_BYTES`，先到哪个算哪个）。
 */
limit?: number | null, };
type IndexBody = { 
/**
 * 行号差。
 */
at: Array<number>, ch: Array<number>, cj: Array<number>, pl: Array<number>, cb: Array<number>, cl: Array<number>, };
type IndexInputs = { 
/**
 * 行号差。
 */
at: Array<number>, u: Array<string>, x: Array<string>, ts: Array<string>, };
type RecordClass = "said" | "reply" | "retry" | "title" | "unread";
```

用到的共用类型（见文末「共用类型」）：`Draw`

错误码：`bad_args` · `failed` · `too_large`

#### `history-user-inputs`

「人说过的话」清单。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --history-user-inputs` · 写入语义：只读（幂等，可安全重试）

请求参数 `UserInputsReq` · 响应 `UserInputs`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type UserInputRow = { 
/**
 * 这一句那一行在记录里的字节起点（分页的续点按它给；逐条认的那一处不知道位置时是 0，由扫的那一处填）。
 */
at: number, 
/**
 * 这一句的行号（与实时行的 `seq` 同一个空间；跳过去时按它物化）。同 `at`，由扫的那一处填。
 */
line: number, uuid: string, 
/**
 * 记录的 `timestamp`；没有 ⇒ 空串。
 */
timestamp: string, 
/**
 * 摘要：多行/多空白压成一行，截到 [`EXCERPT_MAX`]。
 */
excerpt: string, };
type UserInputs = { 
/**
 * 这份清单从哪个字节起（＝ 请求的 `from`）。
 */
from: number, 
/**
 * 这一页管到哪个字节 ＝ 下一次增量该带的 `from`（最后一页 ⇒ 最后一个完整行的末字节）。
 */
end: number, 
/**
 * 下一页从哪个字节起（＝ 下一页第一条那一行的起点）；没有下一页 ⇒ `null`。
 */
next: number | null, 
/**
 * 每条用户输入，对话序。
 */
entries: Array<UserInputRow>, };
type UserInputsReq = { 
/**
 * jsonl 路径（围栏同 `history-read`）。
 */
path: string, 
/**
 * 起点（缺 ⇒ 0；增量传上次的 `end`，下一页传 `next`）。
 */
from?: number | null, 
/**
 * 可选：一页最多几条（一页另有字节上限 `REPLY_PAGE_BYTES`，先到哪个算哪个）。
 */
limit?: number | null, };
```

错误码：`bad_args` · `failed` · `too_large`

#### `history-tail`

一份会话的末尾部分：客户端已有部分如何衔接，并附第一页正文。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 接受 `view`（`rows[]` 为 `read_row`，`rows[].record` 为 `record`） · CLI：`ccm -- --history-tail` · 写入语义：只读（幂等，可安全重试）

请求参数 `HistoryTailReq` · 响应 `HistoryTail`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type Held = { 
/**
 * 该记录的路径（路径变化时无法续读）。
 */
path: string, 
/**
 * 客户端缺少的第一行的行号。
 */
next: number, 
/**
 * 第 `next` 行的起始字节。
 */
next_byte: number, 
/**
 * 后端自用的校验标记（当时文件最后一行的位置与摘要）：客户端只存储、原样传回，不解析。空串 ＝ 当时文件中一行都没有。
 */
mark: string, };
type HistoryTail = { 
/**
 * 衔接方式。
 */
how: TailHow, 
/**
 * 本地副本作废的两种情况（变短 · 被改写）的说明（界面原样显示）；其他衔接方式省略。
 */
said?: string, 
/**
 * `rows` 第一行的行号（续读时为传入的 `held.next`；`handoff` 时为 `total`；其余为 `tail_from`）。
 */
from: number, 
/**
 * 第一页中每个可计行一项（同 `history-read.rows[]`）。
 */
rows: Array<ReadRow>, 
/**
 * 下一页的起点（同 `history-read.next`）。
 */
next: number, 
/**
 * 该段已读完。
 */
eof: boolean, 
/**
 * 读到 `end` 之后要保存的 `held`（下一次原样传回）。
 */
held: Held, 
/**
 * 可计行总数（`line_counts` 口径）。
 */
total: number, 
/**
 * 尾段第一行的行号。
 */
tail_from: number, 
/**
 * 尾段第一行的字节起点（＝ 头段的字节终点）。
 */
split_at: number, 
/**
 * 最后一个完整行（以 `\n` 结尾）之后的字节位置；torn 残尾不属于任何一段。
 */
end: number, };
type HistoryTailReq = { 
/**
 * jsonl 路径（围栏同 `history-read`）。
 */
path: string, 
/**
 * 要最新几行（也是「缺少的行比这更多就不读取那一段」的阈值）。
 */
n: number, 
/**
 * 上一次返回的 `held`（缺省表示本地没有任何记录）。
 */
held?: Held, };
type TailHow = "tail" | "resume" | "handoff" | "truncated" | "rewritten";
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `AlertKind` · `Alt` · `Answer` · `AskOption` · `AskQuestion` · `Attachment` · `Block` · `CellState` · `ChildRunTag` · `Doc` · `Draw` · `Failed` · `FileClass` · `Inl` · `InlNode` · `LineDiff` · `LineDiffKind` · `LineDiffRow` · `LineRecord` · `MathBox` · `MathItem` · `MathPath` · `MdAlign` · `MdBlock` · `MdItem` · `MdNote` · `PlanTitle` · `ReadRow` · `RecordCell` · `ReplyError` · `ResultKind` · `SaidPart` · `Speaker` · `StepAsk` · `StepBody` · `StepResult` · `TaskEnd` · `TextFold` · `TitleBy` · `ToolCard` · `ToolStep` · `TranslateAt` · `TranslateCell` · `UnreadWhy` · `UserText` · `Words`

错误码：`bad_args` · `failed`

#### `session-fork`

从某条消息处分叉出一个新会话。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --session-fork` · 写入语义：动作（不自动重试）

请求参数 `ForkReq` · 响应 `Forked`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type ForkReq = { 
/**
 * 源会话 id（只收 sid、不收路径：按 sid 在记录树里找那份文件）。
 */
sid: string, 
/**
 * 从哪条消息处分叉。
 */
uuid: string, };
type Forked = { 
/**
 * 新会话的 id。
 */
sessionId: string, 
/**
 * 新会话的落点（源文件同目录，`O_EXCL` 新建：撞了就失败，绝不覆盖）。
 */
jsonlPath: string, 
/**
 * 起分叉出来的新会话要的三格。
 */
launch: ForkLaunch, };
```

用到的共用类型（见文末「共用类型」）：`ForkLaunch` · `ForkSlot` · `ForkTerminal` · `ForkWhence` · `ForkWhy`

错误码：`bad_args` · `fork_failed`

#### `resync`

手动对齐：重发这条流上的会话状态。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 仅在流上可用 · 写入语义：只读（幂等，可安全重试）

请求参数 `ResyncReq` · 响应 `Resynced`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type ResyncReq = { 
/**
 * 可选：提供 ⇒ 只同步该会话（关卡 2「同步后重试」，不允许空串）；省略 / `null` ⇒ 整台机器。
 */
sid?: string | null, };
type Resynced = { 
/**
 * 本次补发 `session_added` 通知的会话数。
 */
added: number, 
/**
 * 补发移除的会话数（各 watcher 取最大值：监视的是同一台机器）。
 */
removed: number, 
/**
 * 显示文案（补读的条数 ＋ 差异；无订阅者 ⇒ 对应文案）：后端按本次差异生成，界面原样显示。
 * 写入的 `@ccm_sid` 数 · 补读的行数 · 完成的 watcher 数只体现在该文案中，不单独上线（没有读取方）。
 */
said: string, 
/**
 * 该机器当前可接收但无法执行的命令（同 hello 中的对应字段）：握手之后才安装 tmux 的机器，通过「重新同步」让客户端识别。
 */
unavailable: Array<Unavailable>, };
type Unavailable = { 
/**
 * 命令名 —— 取值空间与 `Hello.commands` **相同**（`inbound::command_names`）。
 * ⚠ 它**必须**同时出现在 `commands` 中：本表表达的是「可接收但无法执行」，
 * 「完全不接收」由不在 `commands` 中表达（客户端 `accepts()` 不发送任何字节）。
 */
command: string, 
/**
 * 无法执行的原因 —— **即实际调用时会返回的命令级 code**（如 `no_tmux`）。
 */
code: string, 
/**
 * 禁用时的说明文本（包含机器名、不显示错误码），由本机后端生成（见上「禁用说明由谁生成」）。
 */
said: string, };
```

错误码：`bad_args`

#### `tasks-list`

一个会话的任务列表。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --tasks-list` · 写入语义：只读（幂等，可安全重试）

请求参数 `TasksListReq` · 响应 `TasksList`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type Task = { 
/**
 * 每项必有，且为字符串（缺失或不是字符串的对象不算任务，跳过）。
 */
id: string, 
/**
 * 同上。
 */
subject: string, 
/**
 * 状态（原文缺失或不是字符串时该对象不算任务）。
 */
status: TaskStatus, 
/**
 * `status` 的显示文字（供读屏朗读；界面原样显示，不自行映射）。
 */
statusText: string, 
/**
 * 字符串数组；原文缺失时为 `[]`（原文为 `null` / 其他类型时该对象不算任务）。
 */
blocks: Array<string>, 
/**
 * 可缺省（原文缺失或为 `null` 时不出现该字段），出现时为字符串。
 */
description?: string, 
/**
 * 正在进行的说明：只在进行中时给出（其他状态下原文即使带有也不输出）。
 */
activeForm?: string, };
type TaskStatus = "pending" | "in_progress" | "completed" | "deleted" | "other";
type TasksList = { 
/**
 * `<tasks>/<sid>/<数字>.json` 中每个任务一项，按该数字升序。
 */
tasks: Array<Task>, 
/**
 * 状态栏标记的文字（「任务 完成数/总数」）；没有任务时为空串。
 */
chip: string, 
/**
 * 该标记的悬停分项（完成 · 进行 · 未开始）；没有任务时为空串。
 */
hint: string, };
type TasksListReq = { 
/**
 * 会话 id（围栏在本体里：走出任务根 ⇒ `bad_args`）。
 */
sid: string, };
```

错误码：`bad_args` · `failed` · `too_large`

#### `terminal-ssh`

为一台机器打开终端时要运行的命令行。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --terminal-ssh` · 写入语义：只读（幂等，可安全重试）

请求参数 `TerminalSshReq` · 响应 `SshCommand`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type SshCommand = { 
/**
 * cc-monitor 自己打开的窗口中运行的完整命令串，由本机后端拼好：请求参数给了 `sid` 且记录目录存在时，为前置段（让运行它的 shell 把窗口标签记录到本机后端的数据目录）
 * ＋ `line` ＋ 收尾段（该命令行一退出就删除该记录；其中是本机数据目录的绝对路径与本机终端方言的写法）；否则就是 `line`。
 */
window: string, 
/**
 * 在本机终端中运行的命令行（远程：Windows PowerShell `& '<ssh 全路径>' -t … -- 'bash -lic …'`，其他平台为同一组参数的 POSIX shell 命令行；本机：即该命令串本身）。
 */
line: string, };
type TerminalSshReq = { 
/**
 * 目标机器的名称。
 */
machine: Machine, 
/**
 * 要在该机器上运行的命令。
 */
command?: string, 
/**
 * 在该机器的这个目录中打开登录 shell（字符串，或非 UTF-8 的 `{"b16": "<hex>"}`）。
 */
cwd?: string | { b16: string }, 
/**
 * 该终端显示的会话（只与 `command` 搭配）：给出时在命令行前附加一段，让运行它的 shell 把自己的窗口标签记录到本机后端的数据目录，点击 ↗ 时先据此在本机查找。
 */
sid?: Sid, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `Sid`

错误码：`bad_args` · `bad_jump` · `refused` · `no_ssh_client` · `unobservable`

#### `session-window`

该会话在本机的位置（窗口标签 · 进程链，或原因）。

接受 `args` · 可取消 · 仅在流上可用 · 写入语义：只读（幂等，可安全重试）

请求参数 `SessionWindowReq` · 响应 `SessionWindow`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type ChainLink = { 
/**
 * 进程号。
 */
pid: number, 
/**
 * 进程名。
 */
name: string, 
/**
 * 启动时刻（系统原始值；无法获取时为 0）。
 */
start: number, };
type FrontAct = { "kind": "connect" } | { "kind": "open-in-terminal" } | { "kind": "open-here" } | { "kind": "copy", detail: string, } | { "kind": "update" } | { "kind": "retry" } | { "kind": "reconnect" };
type FrontCode = "gone" | "unclear" | "refused" | "no-window" | "desktop-wont-switch" | "unsupported" | "several-unregistered" | "several-console" | "several-elevated" | "several-foreign" | "tab-title-ignored" | "tab-no-uia" | "tab-elevated" | "tab-no-console" | "timed-out";
type FrontFace = { title: Words, body: Words, hint?: Words, tone: Tone, acts: Array<FrontAct>, };
type MissedFace = { code: FrontCode, face: FrontFace, };
type SessionWindow = { 
/**
 * 显示它的终端所带的窗口标签（`<shell 进程号>-<起始时刻>`），最近活动的在前；没有时为空。
 */
labels: Array<string>, 
/**
 * 本机上显示它的终端进程向上的进程链（自下而上）；为空当且仅当有 `face`。
 */
chain: Array<ChainLink>, 
/**
 * 进程链为空的原因：渲染好的说明（桌面端按标签也找不到窗口时显示它）。
 */
face?: FrontFace, 
/**
 * 桌面端窗口定位失败的每种结果码对应的说明（每个错误码恰好一条）。
 */
missed: Array<MissedFace>, };
type SessionWindowReq = { 
/**
 * 会话所在的机器（本机为 `<local>`）。
 */
machine: Machine, 
/**
 * 会话 id。
 */
sid: Sid, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `Sid` · `Tone` · `Words`

错误码：`bad_args` · `failed` · `child_timed_out`

#### `session-terminals`

此刻是哪个终端在显示这个会话。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 仅在流上可用 · 写入语义：只读（幂等，可安全重试）

请求参数 `SidReq` · 响应 `Showing`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type Showing = { 
/**
 * 此刻显示它的终端，最近动静在前，最多 16 个。
 */
terminals: Array<Terminal>, 
/**
 * 一个都没有时为什么。
 */
why?: ShownWhy, 
/**
 * 会话在 tmux 里（问它的那台照带给出口：窗口关了时给不给［在终端里打开］）。旧版那台不带 ⇒ 当不在。
 */
tmux: boolean, };
type ShownWhy = "detached" | "no-terminal" | "unreadable";
type SidReq = { 
/**
 * 会话 id。
 */
sid: Sid, };
type SshConnection = { 
/**
 * 对面地址。
 */
clientAddr: string, 
/**
 * 对面端口。
 */
clientPort: number, 
/**
 * 本机地址。
 */
serverAddr: string, 
/**
 * 本机端口。
 */
serverPort: number, };
type Terminal = { 
/**
 * 经 ssh 连过来的那条连接；`null` = 那个终端不是经 ssh 连的（这台机器自己的屏幕上，或别的方式）。
 * 键恒在：产这一格的 `session-terminals` 不是经 ssh 也写 `null`；交来的缺这一键 ⇒ 认不得的形（`bad_args`），不当「不是经 ssh」。
 */
ssh: SshConnection | null, 
/**
 * 最近一次动静（tmux 客户端的 `client_activity`，Unix 秒）；不在 tmux 里 ⇒ `null`。
 */
activity: number | null, 
/**
 * 本机那个终端窗口的标签（`LC_CCM_WINDOW`，形如 `<进程号>-<起始时刻>`）；没送过来 / 形状不对 ⇒ 不带。
 */
window?: string, };
```

用到的共用类型（见文末「共用类型」）：`Sid`

错误码：`bad_args` · `no_such_session` · `failed` · `child_timed_out`

#### `terminals-list`

本机的终端列表（两种宿主结构相同，每行带宿主）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 总期限上限 13 秒（带 `within_ms` / `--within-ms` 时收紧为该值减 2 秒） · 接受 `view`（整个响应为 `terminals_list`） · CLI：`ccm -- --terminals-list` · 写入语义：只读（幂等，可安全重试）

请求参数 `TerminalsListReq` · 响应 `TerminalsList`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type Attached = { 
/**
 * 客户端种类（`terminal-window`）。
 */
kind: "terminal-window", 
/**
 * 连接时刻（秒）。
 */
since: number, };
type StartedBy = { 
/**
 * 会话上的 `@ccm_client`（未声明时为 `null`）。
 */
client: string | null, 
/**
 * 该调用方是否通过身份校验（与 `can.input` 是否为 `true` 是同一个判定；结束还要看 `can.end`）。
 */
mine: boolean, };
type TermSession = { 
/**
 * 会话 id。
 */
sid: string, 
/**
 * agent 类型（未标注时省略）。
 */
agent?: AgentKind, };
type TermState = "running" | "idle" | "program_exited";
type TerminalCan = { 
/**
 * 能否发送文字 / 按键。
 */
input: true | { no: "not_yours" | "not_managed", said: string }, 
/**
 * 能否结束。
 */
end: true | { no: "not_yours" | "not_managed" | "other_windows", said: string }, };
type TerminalItem = { 
/**
 * 该行的不透明句柄（前端不拼接、不解析；发送文字 / 抓屏时原样传回）。
 */
terminal: string, 
/**
 * 终端宿主。
 */
host: TerminalHost, 
/**
 * 显示名（tmux：会话名；托管：`ccm --attach <名>` 识别的名称）。
 */
name: string, 
/**
 * 其中运行着会话且前台是 agent 时为窗格标题；否则为前台程序名。
 */
title: string, 
/**
 * 前台程序名。
 */
program: string, 
/**
 * 当前目录。
 */
cwd: string, 
/**
 * 其中运行着会话（`@ccm_sid`）时才有。
 */
session?: TermSession, 
/**
 * 由谁启动。
 */
started_by: StartedBy, 
/**
 * 当前连接到它的终端客户端；为空表示在后台。
 */
clients: Array<Attached>, 
/**
 * 输入方式：`shared`（tmux：各端都可输入）· `held`（托管：只接受持有者的输入）。
 */
input: TermInput, 
/**
 * 当前状态。
 */
state: TermState, 
/**
 * 该调用方可执行的操作（抓屏不经身份校验、始终可用，不在此列）。
 */
can: TerminalCan, };
type TerminalsList = { 
/**
 * 终端列表（每行一个终端）。
 */
terminals: Array<TerminalItem>, 
/**
 * `false` 表示列表中有无法解析的行（显示为「部分」）。
 */
complete: boolean, };
type TerminalsListReq = { 
/**
 * 自报的前端（1–32 个 `[a-z0-9-]`）：决定每行的 `can` 与 `started_by.mine`。
 */
client?: string, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `InputHolder` · `TermInput` · `TerminalHost`

错误码：`bad_args` · `unobservable` · `child_timed_out`

#### `terminals-board-here`

本机「终端」视图的各行（只列 cc-monitor 启动的，已排序、文字已生成）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --terminals-board-here` · 写入语义：只读（幂等，可安全重试）

请求参数 `BoardHereReq` · 响应 `BoardHere`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type BoardHere = { rows: Array<BoardRow>, 
/**
 * `false` ＝ 列表中有无法解析的行。
 */
complete: boolean, };
type BoardHereReq = { 
/**
 * 自报的前端（决定每行的 `can_end`）。
 */
client?: string, };
```

用到的共用类型（见文末「共用类型」）：`BoardRow` · `BoardTag` · `SessionDot` · `Words`

错误码：`bad_args` · `unobservable` · `child_timed_out`

#### `terminals-board`

「终端」视图的列表（向各机器查询并合并：每台机器一组 · 四个筛选项的计数）。

接受 `args` · 可取消 · CLI：`ccm -- --terminals-board` · 写入语义：只读（幂等，可安全重试）

请求参数 `BoardReq` · 响应 `TerminalsBoard`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type BoardDown = { said: Words, };
type BoardFilter = { tag: BoardTag, label: Words, count: number, };
type BoardGroup = { machine: Machine, name: Words, 
/**
 * 组标题（n 个终端 · m 个后台）。
 */
sub: Words, 
/**
 * 该机器无响应 ⇒ 说明文本；`rows` 为上次响应的结果（状态点一律为 unknown）。
 */
down?: BoardDown, 
/**
 * `false` ＝ 该机器的列表中有无法解析的行。
 */
complete: boolean, rows: Array<BoardRow>, };
type BoardReq = { machines: Array<Machine>, client?: string, };
type TerminalsBoard = { filters: Array<BoardFilter>, groups: Array<BoardGroup>, };
```

用到的共用类型（见文末「共用类型」）：`BoardRow` · `BoardTag` · `Machine` · `SessionDot` · `Words`

错误码：`bad_args`

#### `terminals-end`

跨多台机器结束一批终端（按机器分组执行，按原顺序合并结果说明）。

接受 `args` · 可取消 · CLI：`ccm -- --terminals-end` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `TerminalsEndReq` · 响应 `TerminalsEndReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type TerminalOutcome = { 
/**
 * 目标机器（各机器响应中为其自身 ⇒ 本机；本机合并时替换为该项所属的机器）。
 */
machine: Machine, terminal: string, outcome: SessionState, 
/**
 * 失败的原因码；成功 ⇒ `null`。
 */
why: string | null, 
/**
 * 该机器生成的说明文本；成功 ⇒ `null`。
 */
said: string | null, 
/**
 * 失败项的复制详情（错误码 ＋ 原始错误信息；其他 ⇒ 空串）。
 */
copyDetail: string, 
/**
 * 该机器列表行的标题（远程机器附加机器名）。
 */
title: string, };
type TerminalsEndItem = { machine: Machine, 
/**
 * 列表中的句柄（`terminals-list` · 列表行的 `terminal`）。
 */
terminal: string, };
type TerminalsEndReply = { results: Array<TerminalOutcome>, said: string, failed: boolean, lines: Array<string>, copyDetail: string, };
type TerminalsEndReq = { 
/**
 * 各项（1–64 个，按选中顺序）。
 */
items: Array<TerminalsEndItem>, 
/**
 * 请求方自报的前端（用于「哪个前端的会话」这一维度，同 `terminal-end`）。
 */
client?: string, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `SessionState`

错误码：`bad_args`

#### `monitor-board-here`

监控板中本机的各项（序号 · 是否存活 · 运行中的 agent 数；不识别的不返回）。

接受 `args` · 可取消 · CLI：`ccm -- --monitor-board-here` · 写入语义：只读（幂等，可安全重试）

请求参数 `MonitorHereReq` · 响应 `MonitorHere`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type MonitorHere = { rows: Array<MonitorHereRow>, };
type MonitorHereReq = { sids: Array<string>, };
type MonitorHereRow = { sid: string, 
/**
 * 该机器发出的视图数据中的排序（`face.order`）。
 */
order: number, 
/**
 * 该视图数据的生命周期状态为「运行中」。
 */
live: boolean, 
/**
 * 该机器运行记录中该会话当前运行中的子 agent 数。
 */
running: number, };
```

错误码：`bad_args`

#### `monitor-board`

监控板（向各机器查询并合并：分组 · 组内顺序 · 组头 · 汇总说明）。

接受 `args` · 可取消 · CLI：`ccm -- --monitor-board` · 写入语义：只读（幂等，可安全重试）

请求参数 `MonitorBoardReq` · 响应 `MonitorBoard`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type MonitorAsk = { machine: Machine, sid: string, };
type MonitorBoard = { 
/**
 * 机器数 · 运行中的会话数 · 运行中的 agent 数；没有任何组 ⇒ 空。
 */
summary: Words, groups: Array<MonitorGroup>, };
type MonitorBoardReq = { sessions: Array<MonitorAsk>, };
type MonitorGroup = { machine: Machine, 
/**
 * 组标题（机器名 ＋ 会话数）。
 */
title: Words, 
/**
 * 组内顺序（已排序）。
 */
sids: Array<string>, 
/**
 * 该机器无响应 ⇒ 离线说明文本（`sids` 按请求中的顺序）。
 */
down?: Words, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `Words`

错误码：`bad_args`

#### `terminal-preview`

抓一个终端的一屏（只抓一次，轮询归调用方）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 总期限上限 18 秒（带 `within_ms` / `--within-ms` 时收紧为该值减 2 秒） · CLI：`ccm -- --terminal-preview` · 操作 tmux 终端时需要 tmux（否则返回 `no_tmux`）；托管终端不受影响，hello 的 `unavailable` 不含该命令 · 写入语义：只读（幂等，可安全重试）

请求参数 `TerminalPreviewReq` · 响应 `Preview`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type Cursor = { 
/**
 * 列。
 */
x: number, 
/**
 * 行。
 */
y: number, 
/**
 * 可见。
 */
visible: boolean, };
type Preview = { 
/**
 * 该屏的指纹（16 位十六进制）：内容一变就变，发送文字时带回。
 */
screen: string, 
/**
 * 列数。
 */
cols: number, 
/**
 * 行数。
 */
rows: number, 
/**
 * 光标。
 */
cursor: Cursor, 
/**
 * 自上而下的行（回溯的历史行在最前）。
 */
lines: Array<ScreenLine>, 
/**
 * 实际回溯返回的行数。
 */
scrollback_lines: number, 
/**
 * 请求的行数超过上限，已截断到上限。
 */
capped: boolean, 
/**
 * 抓屏时刻，按查看端时区（请求的 `tz`）写成 `HH:MM:SS`（界面原样显示、不换算）。
 */
captured_at_text: string, };
type ScreenLine = { 
/**
 * 该行文字。
 */
text: string, 
/**
 * 着色段（默认样式不输出段）；`color: false` 时不返回。
 */
spans?: Array<Span>, };
type Span = { 
/**
 * 起始列（含）。
 */
from: number, 
/**
 * 结束列（不含）。
 */
to: number, 
/**
 * 前景：16 色名（`red` · `bright-red` …）或 `#rrggbb`。
 */
fg?: string, 
/**
 * 背景：同 `fg`。
 */
bg?: string, 
/**
 * 粗体。
 */
bold?: true, 
/**
 * 暗淡。
 */
dim?: true, 
/**
 * 斜体。
 */
italic?: true, 
/**
 * 下划线。
 */
underline?: true, 
/**
 * 反色显示。
 */
inverse?: true, };
type TerminalPreviewReq = { 
/**
 * 目标：列表中的句柄（与 `sid` 恰好给一个）。
 */
terminal?: string, 
/**
 * 目标：会话 id（与 `terminal` 恰好给一个）。
 */
sid?: string, 
/**
 * 是否需要颜色；默认 `true`。
 */
color?: boolean, 
/**
 * 额外回溯的行数；默认 0、上限 2000（超出时截到上限，响应带 `capped: true`）。
 */
scrollback?: number, };
```

错误码：`bad_args` · `bad_target` · `not_known` · `ambiguous` · `no_tmux` · `no_server` · `no_such_session` · `capture_failed` · `unobservable` · `child_timed_out`

#### `terminal-input`

往一个终端送字或送键（过身份门）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 总期限上限 18 秒（带 `within_ms` / `--within-ms` 时收紧为该值减 2 秒） · CLI：`ccm -- --terminal-input` · 操作 tmux 终端时需要 tmux（否则返回 `no_tmux`）；托管终端不受影响，hello 的 `unavailable` 不含该命令 · 写入语义：动作（不自动重试）

请求参数 `TerminalInputReq` · 响应 `Sent`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type TerminalInputReq = { 
/**
 * 目标：列表中的不透明句柄（前端不拼接、不解析）。
 */
terminal?: string, 
/**
 * 目标：会话 id（与 `terminal` 恰好给一个）。
 */
sid?: string, 
/**
 * 发送文字：按字面原样发送，不解释成键名；多行按粘贴发送（与 `key` 恰好给一个）。
 */
text?: string, 
/**
 * `text` 之后追加一个回车；默认 `true`（只与 `text` 搭配）。
 */
enter?: boolean, 
/**
 * 发送按键：`esc` · `ctrl-c` · `ctrl-d` · `up` · `down` · `left` · `right` · `tab` · `shift-tab` · `enter` · `backspace` · `page-up` · `page-down`。
 */
key?: string, 
/**
 * 发送前看到的那一屏的指纹；画面已变化时不发送，返回 `refused` ＋ `screen_changed`。
 */
seen_screen?: string, 
/**
 * 自报的前端（用于「哪个前端的会话」这一维判定）。
 */
client?: string, };
```

用到的共用类型（见文末「共用类型」）：`Refused` · `Sent` · `SentAct` · `SentResult`

错误码：`bad_args` · `bad_target` · `no_tmux` · `no_server` · `no_such_session` · `capture_failed` · `unobservable` · `child_timed_out`

#### `terminal-take-input`

替自报的前端接管托管终端的输入。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 总期限上限 18 秒（带 `within_ms` / `--within-ms` 时收紧为该值减 2 秒） · CLI：`ccm -- --terminal-take-input` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `TerminalHoldReq` · 响应 `InputNow`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

用到的共用类型（见文末「共用类型」）：`InputHolder` · `InputNow` · `TermInput` · `TerminalHoldReq`

错误码：`bad_args` · `bad_target` · `not_known` · `ambiguous` · `not_managed` · `not_yours` · `no_such_session` · `unobservable` · `child_timed_out`

#### `terminal-release-input`

交还托管终端的输入。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 总期限上限 18 秒（带 `within_ms` / `--within-ms` 时收紧为该值减 2 秒） · CLI：`ccm -- --terminal-release-input` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `TerminalHoldReq` · 响应 `InputNow`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

用到的共用类型（见文末「共用类型」）：`InputHolder` · `InputNow` · `TermInput` · `TerminalHoldReq`

错误码：`bad_args` · `bad_target` · `not_known` · `ambiguous` · `not_managed` · `not_yours` · `no_such_session` · `unobservable` · `child_timed_out`

#### `session-interrupt`

中断一条会话的当前轮次（不进入输入队列、不更换持有者）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 总期限上限 18 秒（带 `within_ms` / `--within-ms` 时收紧为该值减 2 秒） · CLI：`ccm -- --session-interrupt` · 操作 tmux 终端时需要 tmux（否则返回 `no_tmux`）；托管终端不受影响，hello 的 `unavailable` 不含该命令 · 写入语义：动作（不自动重试）

请求参数 `SessionInterruptReq` · 响应 `Sent`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type SessionInterruptReq = { 
/**
 * 会话 id。
 */
sid: string, 
/**
 * 自报的前端。
 */
client?: string, };
```

用到的共用类型（见文末「共用类型」）：`Refused` · `Sent` · `SentAct` · `SentResult`

错误码：`bad_args` · `bad_target` · `no_tmux` · `no_server` · `no_such_session` · `capture_failed` · `unobservable` · `child_timed_out`

#### `terminal-end`

结束名单里的一个终端。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 总期限上限 18 秒（带 `within_ms` / `--within-ms` 时收紧为该值减 2 秒） · CLI：`ccm -- --terminal-end` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `TerminalEndReq` · 响应 `TerminalEnded`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type TerminalEndReq = { 
/**
 * 目标：名单里的不透明句柄（与 `sid` 恰给一个）。
 */
terminal?: string, 
/**
 * 目标：会话 id（与 `terminal` 恰给一个）。
 */
sid?: string, 
/**
 * 自报的前端（过「哪个前端的会话」那一维）。
 */
client?: string, };
type TerminalEnded = { terminal: string, };
```

错误码：`bad_args` · `bad_target` · `not_known` · `ambiguous` · `no_such_session` · `wrong_owner` · `too_many_windows` · `kill_failed` · `unobservable` · `child_timed_out`

#### `session-commands`

一条会话可用的斜杠命令与 Skill（内置 ＋ 本项目 ＋ 它所用账号的配置目录）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --session-commands` · 写入语义：只读（幂等，可安全重试）

请求参数 `SessionCommandsReq` · 响应 `SessionCommands`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type CommandScope = "builtin" | "project" | "user";
type SessionAct = { 
/**
 * 经 `session-queue-put` 投递到会话的那句消息（由该 agent 声明）。
 */
say: string, 
/**
 * 发送前先确认（清空会话为是；压缩为否）。
 */
confirm: boolean, };
type SessionCommand = { 
/**
 * 命令名（不带 `/`；界面填入输入框的是 `/name `）。
 */
name: string, 
/**
 * 简介；文件中未填写时为 `null`。
 */
text: string | null, 
/**
 * 定义位置。
 */
scope: CommandScope, 
/**
 * 同一字段的显示文字。
 */
scopeText: string, 
/**
 * 发送前先确认。
 */
confirm: boolean, 
/**
 * 需要跟参数（填入后停住等待补全）时该字段的文字（「带参数」）；不需要时为 `null`。
 */
needsArgsText: string | null, 
/**
 * `confirm` 为真时该字段的文字（「先确认」）；为假时为 `null`。
 */
confirmText: string | null, };
type SessionCommands = { 
/**
 * 内置命令在前，其后是本项目级、用户级（各按名称排序）。
 */
commands: Array<SessionCommand>, 
/**
 * 本项目级在前，其后是用户级。
 */
skills: Array<SessionSkill>, 
/**
 * 该 agent 的 Skill 可在输入框中输入 `/名字` 调用（由该 agent 的适配层声明）时，补全列表中排在命令之后；不能时补全中不列出。
 */
skillsSlash: boolean, 
/**
 * 无法读取的文件（每个文件一句说明；不使整条命令失败）。
 */
problems: Array<string>, 
/**
 * ［+］面板分隔线下的「压缩上下文」：发送到会话的那句消息（经 `session-queue-put` 投递到队列）；该 agent 没有时为 `null`（不显示该行）。
 */
compact: SessionAct | null, 
/**
 * 同上，「清空会话」。
 */
clear: SessionAct | null, 
/**
 * 该 agent 的 shell 前缀（agent 输入框为空时，以它开头的输入作为 shell 命令运行）；没有时不带该字段。
 * 读取方是对端后端（`compose-hint` 据此判断 shell 模式）；界面与手机都不读取。
 */
shellPrefix?: string, };
type SessionCommandsReq = { 
/**
 * 会话 id。
 */
sid: Sid, };
type SessionSkill = { 
/**
 * 名称。
 */
name: string, 
/**
 * 简介；未填写时为 `null`。
 */
text: string | null, 
/**
 * 点击时发送到会话的消息（由后端写好，经 `session-queue-put` 投递到队列）。
 */
say: string, };
```

用到的共用类型（见文末「共用类型」）：`Sid`

错误码：`bad_args` · `no_such_session`

#### `compose-hint`

输入框打 `/` 那张补全列表（命令表按台 · 会话缓存，列表刚打开才重拉）。

接受 `args` · 可取消 · CLI：`ccm -- --compose-hint` · 写入语义：只读（幂等，可安全重试）

请求参数 `ComposeHintReq` · 响应 `ComposeHint`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type ComposeEnter = "fill" | "send" | "confirm";
type ComposeHint = { 
/**
 * 文字处于补全形态（第一个字符是 `/`、光标仍在第一个词中）时显示列表；否则收起。
 */
open: boolean, 
/**
 * 排好序的各行（名称以输入文字开头的在前，名称或简介中包含它的在后，各自保持该机器原有的顺序）。
 */
rows: Array<ComposeRow>, 
/**
 * 列表为空时的说明（没有匹配的命令 · 该机器读不出命令表时由该机器给出的说明）；有行时为 `null`。
 */
said: string | null, 
/**
 * 文字以该会话 agent 的 shell 前缀开头时为 shell 模式（列表收起）；否则不带该字段。
 */
shell?: ShellMode, };
type ComposeHintReq = { 
/**
 * 会话所在的机器（本机为 `<local>`）。
 */
machine: Machine, sid: Sid, 
/**
 * 输入框中当前的文字。
 */
text: string, 
/**
 * 光标位于第几个字符（UTF-16 单元，同输入框的 `selectionStart`）。
 */
cursor: number, 
/**
 * 列表刚打开：重新拉取一次该机器的 `session-commands`（此后每输入一个字符只用缓存）。
 */
fresh: boolean, };
type ComposeRow = { 
/**
 * 命令名（不带 `/`）。
 */
name: string, 
/**
 * 简介；未填写时为 `null`。
 */
text: string | null, 
/**
 * 行尾的几个标签（「带参数」「先确认」，同 `session-commands` 中对应字段的文字）。
 */
marks: Array<string>, 
/**
 * 名称中匹配到的那一段 `[起, 止)`（UTF-16 单元）；只在简介中匹配到时为 `null`。
 */
hit: [number, number] | null, 
/**
 * 选中这一行时填入输入框的文字（`/name `）。
 */
fill: string, 
/**
 * 在这一行上按 Enter 时的操作。
 */
enter: ComposeEnter, };
type ShellMode = { 
/**
 * 该 agent 的前缀（输入框中去掉它、提交时补回）。
 */
prefix: string, 
/**
 * 输入框左侧标记的文字。
 */
mark: string, 
/**
 * 输入框的占位文字。
 */
hint: string, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `Sid`

错误码：`bad_args` · `no_such_session`

#### `session-model`

切换模型（终端打开时向该 agent 发送对应的命令行，并从记录中读回切换结果；等待用户输入时不发送；终端已关闭时记录下来，下次恢复时按它启动）。

接受 `args` · 可取消 · CLI：`ccm -- --session-model` · 操作 tmux 终端时需要 tmux（否则返回 `no_tmux`）；托管终端不受影响，hello 的 `unavailable` 不含该命令 · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `SessionModelReq` · 响应 `ModelSwitched`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type ModelSwitched = { 
/**
 * 结果（与切换权限模式共用同一组取值）。
 */
result: ModeSwitchResult, 
/**
 * 读回的显示名（该 agent 写的原文，例如 `Opus 5.5 (1M context)`）；未读到时为 `null`。
 */
model: string | null, 
/**
 * `refused` 的原因（同 `terminal-input`）。
 */
why?: Refused, 
/**
 * 显示说明（已切换 · 未变化 · 结果未知 · 被拒）。
 */
said?: string, };
type SessionModelReq = { 
/**
 * 会话 id。
 */
sid: Sid, 
/**
 * 目标模型（原值；必须是 `session-open-facts` 中该 agent `models` 里的一项）。
 */
model: string, 
/**
 * 自报的前端（用于「哪个前端的会话」这一维判定，同 `terminal-input`）。
 */
client?: string, 
/**
 * 推理强度（必须是该模型 `efforts` 中的一项）；不给时该 agent 使用自己的默认值。
 */
effort?: string, };
```

用到的共用类型（见文末「共用类型」）：`ModeSwitchResult` · `Refused` · `Sid`

错误码：`bad_args` · `unsupported` · `no_such_session` · `no_tmux` · `unobservable` · `child_timed_out`

#### `session-permission`

切换权限模式（终端打开时按该 agent 的循环键，等待重绘并读回，直到切换到目标为止，最多循环一圈；等待用户输入时不按键；终端已关闭时记录下来，下次恢复时按它启动）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --session-permission` · 操作 tmux 终端时需要 tmux（否则返回 `no_tmux`）；托管终端不受影响，hello 的 `unavailable` 不含该命令 · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `SessionPermissionReq` · 响应 `ModeSwitched`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type ModeSwitched = { 
/**
 * 结果。
 */
result: ModeSwitchResult, 
/**
 * 最后读到的权限模式（原值）；未读取 · 无法识别时为 `null`。
 */
mode: string | null, 
/**
 * 同一模式的显示文字（同会话事实 `permissionModeText`：`PermissionFace::text_of`）；未读到 · 该模式没有文字时为 `null`。
 */
modeText: string | null, 
/**
 * `refused` 的原因（同 `terminal-input`）。
 */
why?: Refused, 
/**
 * `unsure` · `refused` 时的显示说明。
 */
said?: string, };
type SessionPermissionReq = { 
/**
 * 会话 id。
 */
sid: Sid, 
/**
 * 目标权限模式（原值；必须是 `session-open-facts` 中该 agent `permissionModes` 里的一项）。
 */
mode: string, 
/**
 * 自报的前端（用于「哪个前端的会话」这一维判定，同 `terminal-input`）。
 */
client?: string, };
```

用到的共用类型（见文末「共用类型」）：`ModeSwitchResult` · `Refused` · `Sid`

错误码：`bad_args` · `unsupported` · `launch_only` · `not_known` · `ambiguous` · `no_tmux` · `tmux_too_old` · `no_server` · `no_such_session` · `capture_failed` · `unobservable` · `child_timed_out`

#### `terminal-follow`

订阅一个终端的画面（有变化时推送整屏，同一时刻只有一帧在途、等待回执；订阅 tmux 终端时目标机器上多一个只读客户端，用户自己配置的 client-attached / client-detached 钩子会被它触发）。

接受 `args` · 在连接内直接完成 · 仅在流上可用 · 操作 tmux 终端时需要 tmux（否则返回 `no_tmux`）；托管终端不受影响，hello 的 `unavailable` 不含该命令 · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `FollowReq` · 响应 `null`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type FollowLive = "snapshot_only" | "stopped";
type FollowRefused = { live: FollowLive, };
type FollowReq = { 
/**
 * 订阅票（客户端铸的不透明串，至多 128 字节，只用一次）；之后的 `terminal_screen` / `terminal_follow_end` 帧带它。
 */
ticket: string, 
/**
 * 目标：名单里的句柄（与 `sid` 恰给一个）。
 */
terminal?: string | null, 
/**
 * 目标：会话 id（与 `terminal` 恰给一个）。
 */
sid?: string | null, };
```

错误码：`bad_args` · `bad_target` · `not_known` · `ambiguous` · `no_tmux` · `tmux_too_old` · `too_many_follows` · `unobservable` · `child_timed_out`

失败时带 `data` 的错误码：`bad_target` ⇒ `FollowRefused` · `not_known` ⇒ `FollowRefused` · `ambiguous` ⇒ `FollowRefused` · `no_tmux` ⇒ `FollowRefused` · `tmux_too_old` ⇒ `FollowRefused` · `too_many_follows` ⇒ `FollowRefused` · `unobservable` ⇒ `FollowRefused` · `child_timed_out` ⇒ `FollowRefused`

#### `terminal-follow-ack`

订阅的第 `seq` 帧画完了（画面有变化就推下一帧）。

接受 `args` · 在连接内直接完成 · 仅在流上可用 · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `AckReq` · 响应 `null`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type AckReq = { ticket: string, 
/**
 * 画完的那一帧的序号。
 */
seq: number, };
```

错误码：`bad_args` · `not_known`

#### `terminal-unfollow`

退订一个终端的画面（幂等，不发收尾帧）。

接受 `args` · 在连接内直接完成 · 仅在流上可用 · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `UnfollowReq` · 响应 `null`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type UnfollowReq = { 
/**
 * 退订未登记的票也返回 `ok`（并记录下来：订阅请求若仍在途中，到达后也不再建立订阅）。
 */
ticket: string, };
```

错误码：`bad_args`

#### `sessions-stop`

停一批会话（逐个答，一个不成不挡下一个）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 总期限上限 392 秒（带 `within_ms` / `--within-ms` 时收紧为该值减 2 秒） · CLI：`ccm -- --sessions-stop` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `SidsReq` · 响应 `Batched`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type Batched = { results: Array<SessionOutcome>, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `SessionOutcome` · `SessionState` · `Sid` · `SidsReq`

错误码：`bad_args` · `unobservable` · `child_timed_out`

#### `sessions-batch`

跨多台机器处理一批会话（按机器分组执行，按原顺序合并结果说明）。

接受 `args` · 可取消 · CLI：`ccm -- --sessions-batch` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `SessionsBatchReq` · 响应 `SessionsBatchReply`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type OpenWindow = { machine: Machine, sid: Sid, 
/**
 * 打开终端时运行的命令行。
 */
line: string, 
/**
 * 启动目录（由该机器展开；没有 ⇒ `null`）。
 */
cwd: string | null, };
type SessionsBatchReply = { results: Array<SessionOutcome>, 
/**
 * 一句汇总（与文件批量操作的汇总句相同）。
 */
said: string, 
/**
 * 有失败项 ⇒ 以错误样式显示。
 */
failed: boolean, 
/**
 * 失败 · 跳过的逐条说明（已格式化的文字）。
 */
lines: Array<string>, 
/**
 * 失败各项的详情段落（全部成功 ⇒ 空串）。
 */
copyDetail: string, 
/**
 * 启动批量操作中需要在窗口中打开的各项（保持原顺序；其他批量操作 ⇒ 空）：打开窗口发生在本机，界面按这些行打开。
 */
windows: Array<OpenWindow>, 
/**
 * 撤销要提交的请求（可撤销操作中已成功的各项，后端已按各自修改前的字段值分组；原样提交给本机）；无法撤销 ⇒ 空。
 */
undo: Array<SessionsBatchReq>, };
```

用到的共用类型（见文末「共用类型」）：`HereGroup` · `Launch` · `Machine` · `SessionItem` · `SessionOutcome` · `SessionState` · `SessionsBatchReq` · `SessionsOp` · `Sid`

错误码：`bad_args`

#### `sessions-where`

一批会话各自位于本机的哪个终端。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 总期限上限 8 秒（带 `within_ms` / `--within-ms` 时收紧为该值减 2 秒） · CLI：`ccm -- --sessions-where` · 写入语义：只读（幂等，可安全重试）

请求参数 `SidsReq` · 响应 `Whereabouts`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type StandingWord = "running" | "ambiguous" | "idle" | "none" | "no_tmux";
type TerminalAt = { 
/**
 * 终端宿主。
 */
host: string, 
/**
 * 名单里那一行的句柄。
 */
terminal: string, };
type Whereabout = { 
/**
 * 会话 id（与入参同序）。
 */
sid: string, 
/**
 * `running` · `ambiguous` · `idle` · `none` · `no_tmux`。
 */
standing: StandingWord, 
/**
 * 带着它的 tmux 会话名。
 */
names: Array<string>, 
/**
 * 与 `names` 同序同数：名单里那一行的句柄。
 */
terminals: Array<TerminalAt>, 
/**
 * 这一条恢复默认放在哪（这台的偏好「恢复时放在哪」× 那条起在哪 × 有没有 tmux · 能不能托管）。
 */
run: Launch, };
type Whereabouts = { results: Array<Whereabout>, };
```

用到的共用类型（见文末「共用类型」）：`Launch` · `Sid` · `SidsReq`

错误码：`bad_args` · `unobservable` · `child_timed_out`

#### `session-open`

启动会话 · 恢复 · 附加（一个请求：放在哪里 ＋ 需要打开终端时要运行的命令行）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 总期限上限 23 秒（带 `within_ms` / `--within-ms` 时收紧为该值减 2 秒） · CLI：`ccm -- --session-open` · 写入语义：动作（不自动重试）

请求参数 `SessionOpenReq` · 响应 `Opened`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type AccountAsk = { "kind": "follow" } | { "kind": "base" } | { "kind": "named", name: string, };
type AccountUnavailable = { 
/**
 * 要的那个号。
 */
requested: string, 
/**
 * 它是这条会话上次用的号（跟随），不是这一次点名的。
 */
pinned: boolean, 
/**
 * 这台的账号清单读得出来。
 */
listKnown: boolean, 
/**
 * 给的显式替代（这台的默认号，与起的那一家同家才给）；`null` ⇒ 只能「不指定号」。
 */
alternative: string | null, 
/**
 * 给不给［登录 {号}］：要的号在清单里、与起的那一家同家、那一行可登录（成品那一格 `login`）⇒ `true`；界面照它给。
 */
login: boolean, };
type ForkFrom = { 
/**
 * 源会话 id。
 */
sid: string, 
/**
 * 分叉点所在的消息。
 */
uuid: string, };
type NewOpen = { 
/**
 * agent 类型（线上的 kind）。必填。
 */
agent: AgentKind, 
/**
 * 工作目录（开头的 `~` 按该机器的用户主目录解析）。
 */
cwd: string, 
/**
 * 用户重命名后的终端名（仅用于 tmux）；缺失 ⇒ 由该机器生成（分叉不接受此字段：名称由源会话的终端名生成）。
 */
tmuxName?: string, 
/**
 * 本次手动填写的启动命令（空 / 缺失 ⇒ 使用该机器偏好中该 agent 类型的启动命令）。
 */
command?: string, 
/**
 * 分叉的源会话（只在此步骤写入分支记录）。
 */
fork?: ForkFrom, 
/**
 * 第一条消息：启动时传给 agent；仅用于 tmux。
 */
prompt?: string, 
/**
 * 本次使用的模型（优先于偏好表）；缺失 ＝ 跟随。
 */
model?: string, 
/**
 * 本次使用的推理强度（`model` 对应模型在 `AgentPick.efforts` 中列出的某一项的原始值）；仅与 `model` 一起使用；缺失 ＝ 使用该 agent 自身的默认值。
 * 传给 agent 的参数按其 `model_args` 生成。
 */
effort?: string, 
/**
 * 启动时的权限模式（该 agent 声明的模式之一）；缺失 ＝ 该机器偏好中为该 agent 设置的模式，未设置 ⇒ 该 agent 自身的默认值。
 */
permissionMode?: string, 
/**
 * 轮换：缺失 · `false` ＝ 新会话加入账号池（按该机器加载的策略判定）；`true` ＝ 该会话不加入账号池（同 `ccm --no-rotation`）。
 */
noRotation?: boolean, 
/**
 * 通过哪个别名启动（一个类别 ＝ 一个别名：即 `ccm @别名`，别名展开的字段在 ccm 侧合并，本次请求提供的字段优先）；缺失 ⇒ 不使用别名。
 */
alias?: string, };
type OpenField = "agent" | "command" | "cwd" | "account" | "place" | "tmuxName";
type OpenRefusal = { 
/**
 * 不行的那一格；整体的（起不来 · 分叉写不成 · 渲不出）⇒ `null`。
 */
field: OpenField | null, 
/**
 * 选不了号（码 `account_unavailable`）⇒ 那一形；别的 ⇒ `null`。
 */
unavailable: AccountUnavailable | null, };
type OpenWhat = { "kind": "new" } & NewOpen | { "kind": "resume", sid: Sid, } | { "kind": "look", sid?: string, session?: string, } | { "kind": "shell", session?: string, cwd?: string, };
type SessionOpenReq = { 
/**
 * 新建 · 恢复指定会话 · 附加到会话 · 打开 shell。
 */
what: OpenWhat, 
/**
 * 缺失 ＝ 跟随：恢复 ⇒ 该会话上次使用的账号；新建 ⇒ 该机器的默认账号；分叉 ⇒ 源会话的账号。
 */
account?: AccountAsk, 
/**
 * 运行位置；缺失 ＝ 由该机器决定（`control/sessions/launch/session_open::default_run`：新建 ⇒ 支持托管则托管、否则用 tmux，分叉沿用源会话的方式；
 * 恢复 ⇒ 按该机器「恢复时的运行位置」偏好）。附加时不接受此字段。
 */
run?: Launch, 
/**
 * 打开窗口的机器即为目标机器（本机 Windows 生成 PowerShell 命令；本机直连时不带工作目录）。
 */
local: boolean, 
/**
 * 本次请求的幂等键（每次点击一个；超时后带同一个键重试 ⇒ 识别为同一请求，不会启动第二个）。缺失 ⇒ 不做幂等识别。
 */
ticket?: string, 
/**
 * 请求方自报的前端（就地输入时经过身份校验，同 `kill`）。
 */
client?: string, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `ArriveAsk` · `ArriveBy` · `Landed` · `Launch` · `LaunchedAccount` · `Opened` · `Refused` · `Sent` · `SentAct` · `SentResult` · `Sid` · `TerminalHost` · `Words`

错误码：`bad_args` · `unknown_agent` · `bad_command` · `no_dir` · `account_unavailable` · `place_unavailable` · `bad_tmux_name` · `tmux_taken` · `record_gone` · `already_live` · `not_hosted` · `wrong_owner` · `unobservable` · `fork_failed` · `fork_unsure` · `refused` · `start_failed` · `child_timed_out` · `launch_pending` · `io_failed`

失败时带 `data` 的错误码：`bad_args` ⇒ `OpenRefusal` · `unknown_agent` ⇒ `OpenRefusal` · `bad_command` ⇒ `OpenRefusal` · `no_dir` ⇒ `OpenRefusal` · `account_unavailable` ⇒ `OpenRefusal` · `place_unavailable` ⇒ `OpenRefusal` · `bad_tmux_name` ⇒ `OpenRefusal` · `tmux_taken` ⇒ `OpenRefusal` · `record_gone` ⇒ `OpenRefusal` · `already_live` ⇒ `OpenRefusal` · `not_hosted` ⇒ `OpenRefusal` · `wrong_owner` ⇒ `OpenRefusal` · `unobservable` ⇒ `OpenRefusal` · `fork_failed` ⇒ `OpenRefusal` · `fork_unsure` ⇒ `OpenRefusal` · `refused` ⇒ `OpenRefusal` · `start_failed` ⇒ `OpenRefusal` · `child_timed_out` ⇒ `OpenRefusal` · `launch_pending` ⇒ `OpenRefusal` · `io_failed` ⇒ `OpenRefusal`

#### `session-arrive`

等起好的会话报到。

接受 `args` · 可取消 · 仅在流上可用 · 写入语义：只读（幂等，可安全重试）

请求参数 `ArriveAsk` · 响应 `ArriveEnd`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type ArriveCan = { attach: Allow, };
type ArriveEnd = { "kind": "arrived", sid: string, } | { "kind": "missed", 
/**
 * 标题（一行）。
 */
title: string, 
/**
 * 等待时长 · 终端状态（一行）。
 */
said: string, 
/**
 * 该终端画面的末几行（原样，多行）；画面为空 · 终端不在 · 无法读取 · 打开窗口启动的为 `null`。
 */
words: string | null, 
/**
 * 启动所在的终端当前仍在时为它在终端列表中的句柄；不在 · 无法读取 · 打开窗口启动的为 `null`。
 */
terminal: string | null, 
/**
 * 可执行的操作（占位页据此显示［接上终端］，不自行判定）。
 */
can: ArriveCan, 
/**
 * 机器标识（同会话视图 `SessionFace.machine` 字段、同一值域）：响应的机器不填写；本机后端转发其他机器的响应时填入该机器的名字。
 */
machine?: string, };
```

用到的共用类型（见文末「共用类型」）：`Allow` · `ArriveAsk` · `ArriveBy` · `Sid` · `TerminalHost` · `Words`

错误码：`bad_args`

#### `session-open-facts`

起新会话那个框要的事实：最近目录 · 能放在哪几种 · 有哪几家 agent · 分叉时原会话的起法。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --session-open-facts` · 写入语义：只读（幂等，可安全重试）

请求参数 `OpenFactsReq` · 响应 `OpenFacts`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type AgentFacts = { 
/**
 * 线上的 kind（传回 `session-open {what: new}` 的 `agent` 字段）。
 */
kind: string, 
/**
 * 该 agent 的显示名称。
 */
text: string, 
/**
 * 启动会话可选的模型（不选则使用该 agent 自己的默认值）；该 agent 未声明时为空。
 */
models: Array<AgentPick>, 
/**
 * 切换模型抽屉的第一项「默认」：会话打开时向 `session-model` 传这个值，即恢复该 agent 自己的默认模型（启动会话时不传它，不选即默认）；
 * 该 agent 未声明时为 `null`。
 */
modelDefault: AgentPick | null, 
/**
 * 抽屉底部的一行：切换模型的副作用（该 agent 自身的行为，例如同时修改该账号之后新会话的默认值）；没有时为 `null`。
 */
modelNote: string | null, 
/**
 * 启动会话可选的权限模式（不提供跳过批准的模式）；该 agent 没有时为空。
 */
permissionModes: Array<AgentPick>, };
type AgentPick = { 
/**
 * 原值（`session-open` 的 `model` / `permissionMode` 接受的就是它）。
 */
value: string, 
/**
 * 显示文字。
 */
text: string, 
/**
 * 该模型可选的推理强度：原值（`session-model` 的 `effort` 接受其中之一）＋ 后端写好的文字，按该 agent 给出的顺序；
 * 缺省 · 为空时该模型不提供推理强度选择（非模型的几项也不带）。
 */
efforts?: Array<AgentPick>, 
/**
 * 不选推理强度时该 agent 使用的强度（`efforts` 中一项的原值）；该 agent 未说明时省略。
 */
defaultEffort?: string, };
type ForkFacts = { 
/**
 * 源会话的 agent 类型（无法确定时为空串）。
 */
agent: AgentKind, 
/**
 * 启动分叉会话所需的三个字段（同 `session-fork` 的 `launch`）。
 */
launch: ForkLaunch, 
/**
 * `at` 那条消息所在的轮次（未给 / 无法确定时为 `null`）。
 */
turn: number | null, 
/**
 * 该轮那句消息按查看端时区（请求的 `tz`）写成的 `HH:MM`（无法确定时为 `null`）。
 */
startText: string | null, 
/**
 * 对话框顶部的说明：「分叉自「{源会话的标题}」 · 轮次 n · 钟面」；无法确定轮次时只显示「分叉自「{标题}」」。标题按该机器的规则取（改过的名称优先于记录中的标题），前端原样显示。
 */
fromText: string, };
type OpenFacts = { 
/**
 * 该机器最近使用过的工作目录（取自各 agent 的记录，新的在前、同一目录只出现一次、最多 8 个）。
 */
recent: Array<RecentDir>, 
/**
 * 该机器支持的运行位置（`run` 字段的可选值，按 `Launch` 的顺序；只有 `direct` 时只能打开终端窗口）。
 */
hosts: Array<Launch>, 
/**
 * 新建对话框默认的「运行于」：同 `session-open {what: new}` 未给 `run` 时采用的方式（能托管就托管；分叉的源会话在 tmux 中时用 tmux）。
 */
run: Launch, 
/**
 * 该机器可启动的 agent 类型（注册表中由本产品启动、默认启动器在该机器 `PATH` 中可找到的；按注册表顺序），各带名称与可选的模型 · 权限模式。
 */
agents: Array<AgentFacts>, 
/**
 * 未给 `forkOf` 时为 `null`。
 */
fork: ForkFacts | null, };
type OpenFactsReq = { 
/**
 * 可选：分叉源会话的 sid。
 */
forkOf?: string, 
/**
 * 可选（与 `forkOf` 一起）：分叉点所在的消息（输入框顶部显示第几轮、时间）。
 */
at?: string, };
type RecentDir = { 
/**
 * 工作目录。
 */
cwd: string, 
/**
 * 该机器按自己的家目录写好的显示格式（`~/…`），两端原样显示。
 */
shown: string, 
/**
 * 同一时刻按请求的 `tz` 写成的显示文字（当天 `HH:MM` · 当年 `MM-DD HH:MM` · 其他年份带年份）。
 */
lastText: string, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `ForkLaunch` · `ForkSlot` · `ForkTerminal` · `ForkWhence` · `ForkWhy` · `Launch`

错误码：`bad_args` · `fork_failed`

#### `session-open-dir`

起新会话前核一个目录：在不在 · 会用哪个终端名。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --session-open-dir` · 写入语义：只读（幂等，可安全重试）

请求参数 `OpenDirReq` · 响应 `DirChecked`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type DirChecked = { 
/**
 * 这个目录不在 ⇒ 写好的那一句（带用户敲的原样），两端照抄；在 ⇒ `null`。
 */
said: Words | null, 
/**
 * 这台按自己的家目录写好的显示形（`~/…`），两端照抄。
 */
shown: string, 
/**
 * 这台此刻会给它铸的终端名（没 tmux ⇒ `null`）。
 */
tmuxName: string | null, };
type OpenDirReq = { 
/**
 * 工作目录（开头的 `~` 按这台的家目录读）。
 */
cwd: string, 
/**
 * 分叉出来的那一条：源会话 sid（铸名按它此刻所在的终端名派生 `<…>-fork-cc`）。
 */
forkOf?: string, };
```

用到的共用类型（见文末「共用类型」）：`Words`

错误码：`bad_args`

#### `session-queue-put`

往一条会话投一句（排进那条会话的队；同 id 只入队一次，同一端按端序号保序）。

接受 `args` · 可取消 · CLI：`ccm -- --session-queue-put` · 写入语义：带幂等键（请求参数 `id` 是发起方生成的编号；相同编号的重复请求返回首次执行的结果）

请求参数 `SessionQueuePutReq` · 响应 `QueuePut`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type QueuePut = { outcome: "queued" | "seen", 
/**
 * 该消息的序号（已发送 · 已取消的没有）。
 */
seq?: number, 
/**
 * 该消息当前状态，由会话所在机器写好（发送中 · 等确认 · 等回答 · 回答后发送 · 已送达 · 已取消），与列表说明相同。
 */
said: string, };
type SessionQueuePutReq = { 
/**
 * 会话所在的机器（本机为 `<local>`）。
 */
machine: Machine, sid: Sid, 
/**
 * 发送端给出的唯一 id（该端待发送队列中这条消息的编号）：同一 id 重复发送只入队一次。
 */
id: string, 
/**
 * 发送端。
 */
end: string, text: string, 
/**
 * 随这条消息发送的附件编号（按顺序）。会话所在机器当场按会话工作目录查找：有一份不存在时拒绝（`attachment_gone`），不写入任何字节。缺省为不带。
 */
attachments?: Array<string>, 
/**
 * 对已发送消息的编辑（确认时才带）：投递时先在会话中回退到 `rewind.to` 那条消息之前，再发送 `text`。普通消息不带。
 */
rewind?: Rewind, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `Rewind` · `Sid`

错误码：`bad_args` · `io_failed` · `queue_unreadable` · `queue_full` · `text_too_long` · `bad_key` · `id_reused` · `doing` · `cut` · `attachment_gone` · `offline` · `unsure`

#### `session-queue-cancel`

从队列中移除一条尚未发送的消息。

接受 `args` · 可取消 · CLI：`ccm -- --session-queue-cancel` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `SessionQueueCancelReq` · 响应 `QueueCancelled`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type QueueCancelled = { 
/**
 * `true` 表示这条消息不会再送达会话（已取消 · 此前已取消 · 先取消后到达记为已取消）；`false` 表示已送达会话或正在发送，无法撤回，未做任何改动。
 */
cancelled: boolean, 
/**
 * 会话所在机器写好的说明（已取消 · 正在发送 · 已送达会话各一句），两端原样显示。
 */
said: string, queue: QueueList, };
type SessionQueueCancelReq = { machine: Machine, sid: Sid, id: string, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `QueueItem` · `QueueList` · `Rewind` · `Sid`

错误码：`bad_args` · `io_failed` · `queue_unreadable` · `offline` · `unsure`

#### `session-queue-read`

一条会话此刻的队列名单。

接受 `args` · 可取消 · CLI：`ccm -- --session-queue-read` · 写入语义：只读（幂等，可安全重试）

请求参数 `SessionQueueReadReq` · 响应 `QueueList`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type SessionQueueReadReq = { machine: Machine, sid: Sid, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `QueueItem` · `QueueList` · `Rewind` · `Sid`

错误码：`bad_args` · `io_failed` · `queue_unreadable` · `offline` · `unsure`

#### `session-rewind-options`

编辑已发送的消息时，点击发送后提供哪些选项（如何回退 · 何时回退）。

接受 `args` · 可取消 · CLI：`ccm -- --session-rewind-options` · 写入语义：只读（幂等，可安全重试）

请求参数 `SessionRewindOptionsReq` · 响应 `RewindOptions`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type RewindChoiceRow = { how: "conversation" | "code_and_conversation", 
/**
 * 该项的文字（由会话所在机器写好）。
 */
text: string, 
/**
 * 默认选中它（只会落在可选的项上）。
 */
default: boolean, 
/**
 * 当前是否可选；不可选时界面显示为灰色并写出 [`Self::why`]。
 */
enabled: boolean, 
/**
 * 不可选的原因（由会话所在机器写好）；可选时省略。
 */
why?: string, };
type RewindOptions = { 
/**
 * 「回退方式」的各项（通用的几种都列出，不可选的显示为灰色并附原因）；为空时表示该 agent 不支持从这里回退（原因见 `said`）。
 */
how: Array<RewindChoiceRow>, 
/**
 * 「回退时机」的各项；为空时表示主 agent 当前空闲（只有后台子 agent 在运行也算空闲），不显示这一行。
 */
when: Array<RewindWhenRow>, 
/**
 * 显示说明（由会话所在机器写好）：`how` 为空时说明为什么无法回退；有选项时说明回退前需要知道的事（这条消息之后启动的子 agent 仍在运行）；都没有时省略。
 */
said?: string, };
type RewindWhenRow = { when: "after_turn" | "now", text: string, default: boolean, };
type SessionRewindOptionsReq = { machine: Machine, sid: Sid, 
/**
 * 被编辑的消息在记录中的 id（同 [`Rewind::to`]）：哪些项可选，根据该消息之后发生的事判定。
 */
to: string, };
```

用到的共用类型（见文末「共用类型」）：`Machine` · `Sid`

错误码：`bad_args` · `no_such_session` · `offline` · `unsure`

#### `aliases-read`

启动文件候选（用于接入设置）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 总期限上限 28 秒（带 `within_ms` / `--within-ms` 时收紧为该值减 2 秒） · CLI：`ccm -- --aliases-read` · 写入语义：只读（幂等，可安全重试）

请求参数 `AliasesReadReq` · 响应 `AliasListing`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type AliasBlockState = { 
/**
 * 这份文件里有没有 cc-monitor 的别名块（**悬空的 BEGIN 也算在**，见 `block_presence`）。
 */
present: boolean, 
/**
 * 块外自己定义的、与清单里某条同名的函数（只提醒，不替人改）。
 */
conflictingFunctions: Array<AliasNameClash>, };
type AliasClash = { 
/**
 * 标题：哪几个名字 · 在哪份哪几行 · 生效的是哪一个（照 [`block::Wins`] 的码写好）。
 */
title: string, 
/**
 * 「复制那几行」交进剪贴板的那一段（`~/…:行号` 一行一处）。
 */
copyLines: string, 
/**
 * 「用清单里的」那一条的说明。
 */
useListHint: string, 
/**
 * 「改名」那一条的说明。
 */
renameHint: string, 
/**
 * 「改名」点开哪一段的表单。
 */
rename: string, };
type AliasDot = "ok" | "warn" | "off";
type AliasListing = { 
/**
 * 候选是哪种 shell 的（`aliases-read` 里就是这台后端说的那一种，[`here_shell`]）：界面照它画平台那几格。
 */
shell: ShellKind, 
/**
 * 这台机器上这种 shell 的启动文件候选（「那一行 source 加进哪份」·「别名块装进哪份」，同一批）。
 */
rcCandidates: Array<AliasStartupFile>, 
/**
 * 人另指的那一份（`read_via` 的 `extra_rc`）过了围栏之后的绝对路径 —— 界面拿它在候选里认出「刚指的是哪一份」。
 */
otherRc: string | null, 
/**
 * 接入那一格的成品（收着那一行的点与同名尾巴 · 按 shell 写好的那几句）。
 */
status: AliasStatus, 
/**
 * 块外与清单同名的那一块（没有同名 ⇒ `null`）。
 */
clash: AliasClash | null, };
type AliasNameClash = { name: string, 
/**
 * 1 起的行号。
 */
line: number, 
/**
 * 新开的终端里敲这个名字，起的是哪一个（[`Wins`]）。
 */
wins: AliasWins, };
type AliasStartupFile = { 
/**
 * 绝对路径。
 */
path: string, 
/**
 * `path` 的显示形（这台按自己的家目录写好的 `~/…`，界面照抄）。
 */
shown: string, 
/**
 * 这份文件今天已经把生成文件 `source` 进去了吗（装过 ccm 别名块的人这一格就是 true）。
 */
sourced: boolean, 
/**
 * 这份文件在不在盘上。POSIX 只列在的（恒 true）；PowerShell 的 `$PROFILE` 常常要装的时候才建。
 */
exists: boolean, 
/**
 * 这份文件里别名块的现状（不在盘上 ⇒ 全空）。
 */
block: AliasBlockState, 
/**
 * 在盘上、可那台后端读不了它（非 UTF-8 · 太大 · 解到 home 外 · I/O）—— 后端原话；`None` = 读得了或不在。
 * 读不了不等于「没有别名块」，两形分开说。
 */
unreadable: string | null, 
/**
 * 加载它的那一代 PowerShell 的执行策略（现问；块装在这里它会不会跑）。POSIX 与人另指的那一份 ⇒ `None`。
 */
policy: PsExecPolicy | null, 
/**
 * 把别名块装进这一份会写几行（与装进去的那一块同源：[`block::render_block`]，方言按这份的扩展名；渲染不出 ⇒ 0）。
 */
blockLines: number, 
/**
 * 接入了这一份时那一行的话（按读回的 shell 写好；加载它的那一代 PowerShell 不跑它 ⇒ 只说接在哪）：界面照抄。
 */
onSaid: string, 
/**
 * 接入这一份成了之后那一句（执行策略挡着或说不清 ⇒ 空：执行策略那一行已在说）：界面照抄。
 */
afterInstall: string, };
type AliasStatus = { dot: AliasDot, 
/**
 * 收着那一行末尾点名同名的那一截（没有同名 ⇒ 空）。
 */
tail: string, 
/**
 * 哪一份都没接入时那一句。
 */
off: string, 
/**
 * 「接入 …」那颗的提示。
 */
installHint: string, 
/**
 * 卸载那一块的小字。
 */
uninstallSub: string, };
type AliasWins = "yours" | "list" | "unclear";
type AliasesReadReq = { rcPath?: string | null, };
type ShellKind = "posix" | "powershell";
```

用到的共用类型（见文末「共用类型」）：`PsExecPolicy` · `PsHost`

错误码：`bad_args` · `refused`

#### `profiles-read`

读回配置文件整份：每段自己写的几项 · 能不能用 · 链接还是终端函数 · 表单回填。

不接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --profiles-read` · 写入语义：只读（幂等，可安全重试）

请求参数 `NoArgs` · 响应 `ProfilesBook`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type ProfileDrop = { label: string, kids: Array<string>, 
/**
 * 删的是盖着内置的那一段 ⇒ 删完那一条就回到内置（当场交、不藏不撤）。
 */
restores: boolean, };
type ProfileKind = "link" | "function";
type ProfileOwnItem = { key: string, slot: ProfileSlotId, vals: Array<string>, line: number, };
type ProfileProblem = { line: number | null, message: string, 
/**
 * 复制详情（有下层原话时才有：TOML 解析器那一句）；没有 ⇒ `null`。
 */
detail: string | null, };
type ProfileRow = { name: string, from: string | null, own: Array<ProfileOwnItem>, agent: Array<string>, usable: boolean, problem: ProfileProblem | null, 
/**
 * 内置的那一段 ⇒ 标上的那个字（「内置」）；其余 ⇒ `null`。
 */
badge: string | null, drop: ProfileDrop | null, kind: ProfileKind, functionWhy: string | null, 
/**
 * 写成函数时写在哪份文件、写成什么。
 */
functionLine: string | null, 
/**
 * 树里那一行（按表单同一套词写好）。
 */
said: string, form: ProfileForm, 
/**
 * 在这台终端里起它的那一行（[`super::start_line`]）：终端屏照抄、敲进去。
 */
start: string, };
type ProfileSlot = { id: ProfileSlotId, label: string, };
type ProfileTmuxNaming = { mode: ProfileTmuxMode, text: string, };
type ProfilesBook = { 
/**
 * 配置文件的路径。
 */
path: string, 
/**
 * `path` 的显示形（这台按自己的家目录写好的 `~/…`，界面照抄）。
 */
pathShown: string, 
/**
 * 盘上那份的版本（不在 ⇒ `null`），存的时候当 `ifRev` 交回 `profiles-write`。
 */
rev: string | null, 
/**
 * 上次 cc-monitor 写过之后有人改过 ⇒ 那份的修改时刻（按看的那一台的时区写好）；没改过 ⇒ `null`。
 */
editedAt: string | null, 
/**
 * TOML 本身写坏 ⇒ 那一处（这时 `profiles` 为空、不能按条目改）；否则 `null`。
 */
fileProblem: ProfileProblem | null, profiles: Array<ProfileRow>, 
/**
 * 这台存好的几组会话（`[set."组名"]`，照写下的先后）；一组写错只那一组带 `problems`。
 */
sets: Array<SetOut>, 
/**
 * 链接住的目录（`~/.cc-monitor/bin`）。
 */
binDir: string, 
/**
 * 这台的账号表（具名号，按账号库的顺序；表单「账号」那一格的选项）。
 */
accounts: Array<string>, 
/**
 * 这台有没有 tmux（「在哪起」那一格选不选得了 tmux 看它）；探不出 ⇒ `null`。
 */
tmux: boolean | null, 
/**
 * 表单各格的标签，按表单从上到下的顺序（表单 · 删一段时「会丢哪几项」那一句照它写格名）。
 */
slots: Array<ProfileSlot>, 
/**
 * 「在哪起」那三种 tmux 取名各一句（怎么取名 ＋ 撞名时怎样），按 auto · fixed · base。
 */
tmuxNaming: Array<ProfileTmuxNaming>, 
/**
 * 起始表单：表单里点「改」那一格时，那一格从这一份取（账号那一格：这台有号 ⇒ 第一个号，没有 ⇒ 不选号）。
 */
start: ProfileForm, };
type SetOut = { name: string, rows: Array<SetRowOut>, problems: Array<ProfileProblem>, };
type SetRowOut = { cwd: string, alias: string, n: number, tabGroup: string | null, line: number, };
```

用到的共用类型（见文末「共用类型」）：`NoArgs` · `ProfileAccountPick` · `ProfileCwdCase` · `ProfileForm` · `ProfileSlotId` · `ProfileTmuxMode` · `ProfileTmuxPick` · `Tab`

错误码：`bad_args` · `refused`

#### `profiles-resolve`

一段合并后的合并表与「等于」行（可按未保存的表单计算）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --profiles-resolve` · 写入语义：只读（幂等，可安全重试）

请求参数 `ProfilesResolveReq` · 响应 `ProfileResolved`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type ProfileInherit = { slot: ProfileSlotId, said: string, };
type ProfileMergeRow = { key: string, slot: ProfileSlotId, label: string, vals: Array<string>, said: string, from: string, 
/**
 * 「来自 {from}」（新建框单个页那几格照摆）。
 */
fromSaid: string, overriddenBy: string | null, };
type ProfileResolved = { 
/**
 * 继承链（父 → 子）。
 */
chain: Array<string>, rows: Array<ProfileMergeRow>, 
/**
 * 表单每格继承来的那一句（按 [`SLOTS`] 的顺序带全；没人写 ⇒ 「未填」）：表单里没写的那一格照摆。
 */
inherit: Array<ProfileInherit>, 
/**
 * 这台后端算的「等于」那一行（同 `ccm @名 -- --ccm-print`）；算不出 ⇒ `null`。
 */
line: string | null, 
/**
 * 「等于」那一行的短形（设置页那一格照抄）；算不出 ⇒ `null`。
 */
lineShort: string | null, 
/**
 * 算不出那一行时 ccm 的原话。
 */
lineError: string | null, 
/**
 * 合不下来 ⇒ 那一句（同终端里敲这个名字）；否则 `null`。
 */
problem: string | null, };
type ProfilesResolveReq = { 
/**
 * 哪一段（带 `edit` 时是正在改的那一段原来的名字，新增写表单里的名字）。
 */
name: string, edit?: ProfileForm | null, 
/**
 * `~` 打头按这台家目录展开。
 */
at?: string | null, };
```

用到的共用类型（见文末「共用类型」）：`ProfileAccountPick` · `ProfileCwdCase` · `ProfileForm` · `ProfileSlotId` · `ProfileTmuxMode` · `ProfileTmuxPick` · `Tab`

错误码：`bad_args` · `refused`

#### `profiles-impact`

这几处改动会让哪几段合下来变（改前改后）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --profiles-impact` · 写入语义：只读（幂等，可安全重试）

请求参数 `ProfilesImpactReq` · 响应 `ProfilesImpact`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type ProfileAffected = { name: string, changes: Array<ProfileSlotChange>, problem: string | null, };
type ProfileSlotChange = { slot: ProfileSlotId, label: string, before: string, after: string, };
type ProfilesImpact = { affected: Array<ProfileAffected>, };
type ProfilesImpactReq = { changes: Array<ProfileOp>, };
```

用到的共用类型（见文末「共用类型」）：`ProfileAccountPick` · `ProfileChildren` · `ProfileCwdCase` · `ProfileForm` · `ProfileOp` · `ProfileSlotId` · `ProfileTmuxMode` · `ProfileTmuxPick` · `RowEdit` · `SetEdit` · `Tab`

错误码：`bad_args` · `refused`

#### `profiles-bases`

「基于」下拉能选的几段（选了不成圈）。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --profiles-bases` · 写入语义：只读（幂等，可安全重试）

请求参数 `ProfilesBasesReq` · 响应 `ProfilesBases`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type ProfileBase = { name: string, from: string | null, said: string, selectable: boolean, };
type ProfilesBases = { bases: Array<ProfileBase>, };
type ProfilesBasesReq = { name: string, };
```

错误码：`bad_args` · `refused`

#### `profiles-write`

按条目改配置文件（手写的注释与排版留着），照它补链接 / 终端函数。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --profiles-write` · 写入语义：动作（不自动重试）

请求参数 `ProfilesWriteReq` · 响应 `ProfilesWriteDone`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type ProfilesWriteDone = { rev: string | null, reload: string | null, };
type ProfilesWriteReq = { changes: Array<ProfileOp>, ifRev: string | null, };
```

用到的共用类型（见文末「共用类型」）：`ProfileAccountPick` · `ProfileChildren` · `ProfileCwdCase` · `ProfileForm` · `ProfileOp` · `ProfileTmuxMode` · `ProfileTmuxPick` · `RowEdit` · `SetEdit` · `Tab`

错误码：`bad_args` · `refused` · `stale`

#### `set-plan`

补足一组会话的预览：每行已有几个 · 再起几个 · 进哪个组 · 起不了的原因。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --set-plan` · 在没有 tmux 的机器上不可用（hello 的 `unavailable` 列出该命令，错误码 `no_tmux`） · 写入语义：只读（幂等，可安全重试）

请求参数 `SetPlanReq` · 响应 `SetPlan`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type RowPlan = { cwd: string, alias: string, 
/**
 * 要补足到几个。
 */
want: number, 
/**
 * 此刻已有几个。
 */
have: number, 
/**
 * 这一下再起几个（起不了 ⇒ 0）。
 */
more: number, 
/**
 * 起出来的进哪个标签页组。
 */
group: string, 
/**
 * 这一行起不了的原因（能起 ⇒ `null`）。
 */
blocked: string | null, 
/**
 * 这一行写成一段：「目录 组名 已有/要的」，起不了 ⇒「目录 原因」（组菜单那一项悬停侧卡里的一行）。
 */
said: string, 
/**
 * 「已有 n」。
 */
haveSaid: string, 
/**
 * 右侧那一格：「再起 n」· 够了「—」· 起不了 ⇒ 原因。
 */
moreSaid: string, 
/**
 * 这一行的个数还能不能再加一（一行上限 · 一组合计上限都没到）。
 */
canMore: boolean, 
/**
 * 不能再加的那一句（能加 ⇒ `null`）。
 */
moreWhy: string | null, };
type SetPlan = { rows: Array<RowPlan>, more: number, 
/**
 * 组菜单那一项的第二行：「N 个目录 · M 个会话」（有起不了的行 ⇒ 再写「K 行起不了」）。
 */
short: string, 
/**
 * 右侧那一格：「再起 N」· 都够了「已齐」。
 */
moreSaid: string, 
/**
 * 预览末行：合计再起几个。
 */
totalSaid: string, 
/**
 * 主按钮的字：「启动 N」· 都够了「已齐」。
 */
startSaid: string, };
type SetPlanReq = { name?: string, rows?: Array<RowEdit>, };
```

用到的共用类型（见文末「共用类型」）：`RowEdit`

错误码：`bad_args` · `no_tmux` · `no_such_set` · `refused`

#### `set-launch`

照存好的一组补足、逐条起：起之前写好组注解，一条不行不挡别的。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --set-launch` · 在没有 tmux 的机器上不可用（hello 的 `unavailable` 列出该命令，错误码 `no_tmux`） · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `SetLaunchReq` · 响应 `SetLaunched`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type GroupRef = { id: string, name: string, };
type RowLaunched = { cwd: string, alias: string, group: GroupRef | null, opened: Array<Opened>, 
/**
 * 没起成的那几条：各是交出去那一形失败（`session-open` 回的码 · 那一句 · 复制详情）。
 */
failed: Array<Failed>, blocked: string | null, };
type SetLaunchReq = { name: string, };
type SetLaunched = { rows: Array<RowLaunched>, started: number, failed: number, 
/**
 * 起完那一句：全成「已启动 n」· 有没成的「启动 成/全」。
 */
said: string, 
/**
 * 没成的逐条一行「别名 启动失败 · 原因」（全成 ⇒ 空串）。
 */
detail: string, };
```

用到的共用类型（见文末「共用类型」）：`AgentKind` · `ArriveAsk` · `ArriveBy` · `Failed` · `Landed` · `LaunchedAccount` · `Opened` · `Refused` · `Sent` · `SentAct` · `SentResult` · `Sid` · `TerminalHost` · `Words`

错误码：`bad_args` · `no_tmux` · `no_such_set` · `refused`

#### `aliases-block-render`

别名块预览。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --aliases-block-render` · 写入语义：只读（幂等，可安全重试）

请求参数 `BlockReq` · 响应 `BlockText`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type BlockText = { text: string, };
```

用到的共用类型（见文末「共用类型」）：`BlockReq`

错误码：`bad_args` · `refused`

#### `aliases-block-install`

别名块装进人选的那份启动文件。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --aliases-block-install` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `BlockReq` · 响应 `BlockDone`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

用到的共用类型（见文末「共用类型」）：`BlockDone` · `BlockReq`

错误码：`bad_args` · `refused`

#### `aliases-block-remove`

别名块卸掉。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · CLI：`ccm -- --aliases-block-remove` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `BlockReq` · 响应 `BlockDone`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

用到的共用类型（见文末「共用类型」）：`BlockDone` · `BlockReq`

错误码：`bad_args` · `refused`

#### `powershell-policy-set`

把该版本 PowerShell 的执行策略设为当前用户 `RemoteSigned`。

接受 `args` · 不可取消（阻塞类，`cancel` 返回 `not_cancellable`） · 总期限上限 28 秒（带 `within_ms` / `--within-ms` 时收紧为该值减 2 秒） · CLI：`ccm -- --powershell-policy-set` · 写入语义：幂等（重复执行结果相同，可安全重试）

请求参数 `PolicySetReq` · 响应 `PolicySet`（由 Rust 生成的 TS 声明，界面使用的版本位于 `generated/sessions/TypedCommands.ts`）：

```ts
type PolicySet = { 
/**
 * 形状同 `aliases-read` 候选里的 `policy`。
 */
policy: PsExecPolicy, 
/**
 * 设的那一下没成的原因词（组策略压着时 PowerShell 会报；它的原话只记后端日志）；`null` = 没报。
 */
setError: string | null, };
type PolicySetReq = { 
/**
 * `powershell`（5.1）· `pwsh`（7）。
 */
host: PsHost, };
```

用到的共用类型（见文末「共用类型」）：`PsExecPolicy` · `PsHost`

错误码：`bad_args` · `refused`

## 共用类型

```ts
type AgentKind = string;
type AlertKind = "note" | "tip" | "important" | "warning" | "caution";
type Allow = { "can": "yes" } | { "can": "no", why: Words, };
type Alt = { "t": "prose", blocks: Array<MdBlock>, };
type Answer = { "kind": "approved" } | { "kind": "picked", options: Array<string>, };
type ArriveAsk = { 
/**
 * 用于识别它的字段。
 */
by: ArriveBy, 
/**
 * 启动前该机器的报到序号：只识别此后的报到。
 */
since: number, 
/**
 * 启动所在的终端（tmux 会话名 · 托管终端的句柄；未报到时抓取该屏作为原始输出）；打开窗口启动的为 `null`。
 */
session: string | null, 
/**
 * `session` 终端所在的宿主类型（启动会话时确定）；打开窗口启动的为 `null`。
 */
host: TerminalHost | null, };
type ArriveBy = { "kind": "sid", sid: Sid, } | { "kind": "cwd", cwd: string, };
type AskEnd = { id: string, said: Words, stays: boolean, };
type AskKind = "approve" | "answer" | "plan";
type AskOption = { label: string, description?: string, };
type AskQuestion = { 
/**
 * 题目前的小标签（原文）。没有时省略。
 */
header?: string, 
/**
 * 题目（原文）。
 */
question: string, 
/**
 * 可选几项（`true` ＝ 多选）。
 */
multi: boolean, options: Array<AskOption>, };
type AttachAct = "retry" | "repick";
type AttachCardPhase = { "kind": "queued" } | { "kind": "moving" } | { "kind": "landed" } | { "kind": "refused", said: string, } | { "kind": "failed", said: string, } | { "kind": "lost" };
type AttachDraftShown = { draft: string, cards: Array<AttachDraftShownCard>, note: AttachFaceNote | null, 
/**
 * 连接断开、有排队项在等待重新连接。
 */
offline: boolean, 
/**
 * 全部写入完成（没有卡片也算）：➤ 才可点击。
 */
ready: boolean, };
type AttachDraftShownCard = { key: string, name: string, phase: AttachCardPhase, done: number, bytes: number, id: string | null, line: string | null, remove: string, class: FileClass, class_text: string, };
type AttachFaceNote = { text: string, act: AttachAct | null, dashed: boolean, };
type Attachment = { name: string, 
/**
 * 相对会话工作目录的路径。
 */
rel: string, 
/**
 * 类别（按名称判定，后端 `common/file_class.rs` 的 `class_of_name`）。
 */
class: FileClass, 
/**
 * 类别名称（由该机器写好）：chip 上的类别文字。
 */
classText: string, 
/**
 * 该文件当前的大小；已不存在时省略。
 */
bytes?: number, 
/**
 * 大小的显示文字（由该机器写好）；已不存在时省略。
 */
sizeText?: string, 
/**
 * 该机器已清理（超过七天 · 在草稿上移除过）时为 `true`：显示「已清理」、不可点击。
 */
gone?: boolean, };
type AutoAnswer = { 
/**
 * 挂起的提问等待满几分钟仍无人回答时自动代答；补丁中给 0 ＝ 关闭（移除该字段）。
 */
afterMin: number, 
/**
 * 自动代答的内容；缺省时使用后端的默认内容。
 */
say?: string, };
type Block = { "type": "prose", doc: Doc, 
/**
 * 树分段时下方的「展开 {大小}」按钮：后端按原文字节数写好该字段，两端原样放入按钮、不做插值。
 */
more: Words, } | { "type": "text", text: string, 
/**
 * 正文的字节数（UTF-8）：界面显示「展开 3.0 KB」时据此，不自行计算。
 */
bytes: number, } | { "type": "thinking", text: string, 
/**
 * 折叠时显示的一行：正文第一个非空行，截断到一行可读文字的长度（截断时加「…」）；正文为空时为空串。两端原样显示，不自行截断。
 */
preview: string, } | { "type": "tool_use", id: string, name: string, input: unknown, } | { "type": "tool_result", 
/**
 * 对应的工具调用。
 */
for: string, 
/**
 * 结果内容（正文 / 图片块；原文是一个字符串时已归为一个正文块）。
 */
content: Array<Block>, isError: boolean, 
/**
 * 内容的字节数（各正文块的 UTF-8 字节 ＋ 各图片的原图字节）：输出端省略内容后仍保留。
 */
bytes: number, 
/**
 * `bytes` 的显示文字（`3.0 KB`）：后端按字节数写好，两端原样显示、不自行换算。
 */
sizeText: Words, } | { "type": "image", 
/**
 * 图片类型（`image/png` …）。
 */
mediaType: string, 
/**
 * 原图的字节数（base64 解码之后）。
 */
bytes: number, 
/**
 * 图片所在的行：该行在记录中的起始字节偏移（转换时写入）。
 */
at: number, 
/**
 * 该行中的第几张（从 0 起，按块的顺序深度优先，工具结果中的也计入）。
 */
n: number, };
type BlockDone = Record<symbol, never>;
type BlockReq = { rcPath: string, };
type BoardRow = { 
/**
 * 该行在整个列表中的键（不透明、多次查询之间保持稳定）：出口按它识别行。
 */
key: string, 
/**
 * 终端句柄（`terminals-list` 的对应字段；截屏 · 订阅画面 · 发送文本时传回）。
 */
terminal: string, 
/**
 * 终端名称（`terminals-list` 中该行的 `name`：tmux 为会话名，托管终端为 `ccm --attach <名称>` 识别的名称）。
 */
name: string, 
/**
 * 其中运行的会话。
 */
sid?: string, dot: SessionDot, 
/**
 * 状态点的名称（屏幕阅读器 · 悬停提示）。
 */
dot_name: Words, title: Words, 
/**
 * 独立终端窗口的系统标题（标题 · 终端 · 机器名）：在合并各机器结果时写入（合并时才知道机器名），单台机器的结果中为空。
 */
window_title: Words, 
/**
 * 标题为命令原文、以等宽字体显示（无会话的终端）。
 */
mono: boolean, 
/**
 * 标题旁的徽标（等待用户处理 ⇒ 该状态的短名称）。
 */
badge?: Words, 
/**
 * 第二行（账号或「无会话」· 目录）。
 */
meta: Words, 
/**
 * 第二行末尾的标签（后台 · 终端窗口 ×n · 已退出）。
 */
chips: Array<Words>, 
/**
 * 行末字段（现在 · 1m · 2h）。
 */
at_text: Words, 
/**
 * 该行属于哪些筛选项（不含 `all`）。
 */
tags: Array<BoardTag>, 
/**
 * 搜索时用于匹配的字符串（标题 · 目录 · 终端名，已转小写）。
 */
find: string, 
/**
 * 是否可以结束。
 */
can_end: true | { no: "not_yours" | "not_managed" | "other_windows", said: string }, };
type BoardTag = "all" | "session" | "bare" | "background";
type Can = { 
/**
 * `yes` 可恢复 · `switch` 运行中（切换过去）· `bg` 分叉会话（恢复主会话）· `no` 无法识别 agent 类型（不能恢复）。
 */
resume: CanResume, 
/**
 * 不提供恢复时的原因（`bg` · `no` 的说明，由后端写好、界面原样显示）；提供时省略。
 */
resumeWhy?: Words, 
/**
 * 恢复时能否选择账号。
 */
accounts: boolean, 
/**
 * 能否从某一轮分叉。
 */
fork: boolean, 
/**
 * `yes` · `live` 运行中（需先结束）· `unsure` 无法确定是否在运行。
 */
delete: CanDelete, };
type CanClose = { "can": "quiet" } | { "can": "menu" } | { "can": "no", why: Words, };
type CanDelete = "yes" | "live" | "unsure";
type CanResume = "yes" | "switch" | "bg" | "no";
type CanSay = { "can": "yes", hint: Words, } | { "can": "no", why: Words, };
type CanView = { "can": "yes", said: Words, open: TermOpen, } | { "can": "no", why: Words, };
type CellState = { "t": "ready", alt: Alt, } | { "t": "pending", note: string, } | { "t": "failed", said: Failed, note: string, } | { "t": "same" };
type ChildRunTag = { label: string, kind?: string, };
type Doc = { blocks: Array<MdBlock>, 
/**
 * 长正文分段：第 i 段（i ≥ 1）从 `blocks[segs[i-1]]` 起；只有一段时为空。
 */
segs: Array<number>, };
type Draw = "card" | "steps" | "strip" | "none";
type Entry = { starred: boolean, customTitle: string | null, 
/**
 * 单个会话的设置：`on` 隐藏 · `off` 不隐藏 · 缺省 ＝ 按规则。
 */
hide?: Hide, 
/**
 * 无人回答的提问等待几分钟后自动代答一句（判定在后端 `control::sessions::asks`）；缺省 ＝ 关闭。
 */
autoAnswer?: AutoAnswer, 
/**
 * 终端关闭时切换的模型 / 权限模式，下次恢复时据此启动（只由那两条切换命令写入）；缺省 ＝ 未记录。
 */
resumeWith?: ResumeWith, 
/**
 * 该会话所在的组（组 id；组名等复制在本机注解文件的 `groups` 一节，每台机器只记录自己有组员的组）。一条会话可属于多个组；为空 ＝ 不在组中。
 */
groups?: Array<string>, 
/**
 * 固定（随组一起跨端同步）；缺省 ＝ 未固定。
 */
pinned?: boolean, 
/**
 * 会话栏上的顺序（分数索引字符串，比较与生成方法在 `face_core::bar`）；缺省 ＝ 未调整过。
 */
rank?: string, 
/**
 * 在会话栏上关闭的时刻（毫秒，本机时钟）：此后未再改动则不在会话栏上；缺省 ＝ 未关闭过。
 */
dismissed?: number, updatedAt: number, };
type FactsClock = { text: Words, from: number, };
type Failed = { code: string, said: string, detail: string, data?: unknown, };
type FileClass = "folder" | "text" | "code" | "image" | "archive" | "pdf" | "link" | "other";
type ForkLaunch = { cwd: ForkSlot<string>, 
/**
 * 值 `null` ＝ 账号 0，字符串 ＝ 账号名。
 */
account: ForkSlot<string | null>, terminal: ForkSlot<ForkTerminal>, };
type ForkSlot<T> = { "kind": "known", value: T, from: ForkWhence, } | { "kind": "unknown", why: ForkWhy, };
type ForkTerminal = { "host": "tmux", terminal: string, } | { "host": "none" };
type ForkWhence = "record" | "process" | "terminal_list";
type ForkWhy = "exited" | "no_cwd" | "live_no_account";
type GroupCan = { rename: Allow, dissolve: Allow, 
/**
 * 能否嵌入其他组（可嵌入哪些组见 [`GroupRead::into`]）。
 */
nest: Allow, 
/**
 * 移到顶层：只有嵌在其他组中的用户组才有（取值同 `nest`）；顶层组 · 隐藏组时省略（前端不显示该项）。
 */
top?: Allow, };
type GroupCount = { dot: SessionDot, n: number, word: string, 
/**
 * 组头的说明（例如「需手动 2」，前端原样显示）。
 */
text: string, };
type GroupKind = "user" | "hidden";
type GroupKnown = { "is": "now" } | { "is": "before", at: string, } | { "is": "unknown" };
type GroupMember = { origin: string, sid: string, pinned: boolean, face: SessionFace, facts: MemberFacts, };
type GroupRead = { id: string, kind: GroupKind, can: GroupCan, 
/**
 * 名称：各分片中 `named` 最新的那一份（所有分片都没有记录时省略）。
 */
name: string | null, 
/**
 * 显示名称（前端原样显示）：有名称时为名称；没有时如实说明未知。
 */
title: string, 
/**
 * 各分片中最早的建组时刻（没有记录时省略）。
 */
made: number | null, 
/**
 * 所取名称的设定时刻（没有记录时省略）：加入组时与名称一起复制到组员所在机器。
 */
named: number | null, known: GroupKnown, 
/**
 * 父组（已合并、已断环 · 已截断深度；顶层时省略）。
 */
parent?: string, 
/**
 * 层级（顶层为 1）。
 */
depth: number, 
/**
 * 当前可嵌入的组（按先序）。
 */
into: Array<string>, 
/**
 * 直属组员：按请求中的机器顺序、再按 sid 排列（子组的组员不在这里）。
 */
members: Array<GroupMember>, 
/**
 * 组头计数：整棵子树中的（同一条只计一次）。
 */
counts: Array<GroupCount>, };
type HereGroup = { id: string, name: string, made: number, named: number, 
/**
 * 名称的修改次数（该分片记录的）。
 */
nameRev?: number, 
/**
 * 父组 id（缺省为顶层）。
 */
parent?: string, 
/**
 * 父组的修改时刻（毫秒，该机器的时钟；未修改过为 0）。
 */
parented?: number, 
/**
 * 父组的修改次数（该分片记录的）。
 */
parentRev?: number, };
type Hidden = { by: HiddenBy, said: string, };
type HiddenBy = "self" | "alias" | "launch" | "once" | "child" | "bg";
type Hide = "on" | "off";
type HistoryGroup = { key: string, 
/**
 * agent 类型；无法识别时省略。
 */
agent?: AgentKind, projectName: string, projectPath: string, projectDir: string, count: number, 
/**
 * 组头的「会话 N」字段（后端按 `count` 写好，界面原样显示）。
 */
countText: Words, 
/**
 * 有运行中的会话时为 `true`；有无法判断的时为 `null`；都未运行时为 `false`。
 */
hasLive: boolean | null, starred: boolean, 
/**
 * 组内最近一次活动的文字（与行尾字段写法相同）；无法读取的组为 `null`。
 */
atText: string | null, 
/**
 * 多台机器的组合并为一列时按它排序（大的在前）。
 */
order: number, 
/**
 * 无法读取的记录目录：原因。
 */
failed: string | null, 
/**
 * 请求的目标机器（与请求参数 `origin` 是同一个机器名；本机为字面量 `"<local>"`）。
 */
origin: Machine, };
type HistoryMachineRead = { "is": "ok", notice: string | null, } | { "is": "stale", why: string, at: string, } | { "is": "failed", why: string, } | { "is": "unread" };
type HistoryRow = { 
/**
 * agent 类型（线上的 kind）；无法识别 agent 类型时省略（小标签显示说明，恢复项为 `no`）。
 */
agent?: AgentKind, sessionId: string, projectPath: string, projectName: string, aiTitle: string | null, firstUserExcerpt: string, title: string, startedAt: number, updatedAt: number, jsonlPath: string, messageCountApprox: number, isBg: boolean, starred: boolean, customTitle: string | null, 
/**
 * 隐藏字段（判定只在后端 `history/session_hidden.rs`）；不隐藏时为 `null`（该字段始终存在）。
 */
hidden: Hidden | null, forkedFromSessionId?: string, projectDir: string, group: string, lastAccount?: string, 
/**
 * 显示标题：用户改过的标题 ＞ 标题 ＞ 第一句。
 */
label: Words, 
/**
 * 改过的标题 · 标题 · 第一句都没有（界面显示「没有说过话的会话」）。
 */
untitled: boolean, 
/**
 * 该机器当前对这一行的说明（存活的会话按其进程状态文件判断正在做什么；无法判断存活时为状态不明）。
 */
face: SessionFace, can: Can, 
/**
 * 菜单中的归档项（后端 `history/listing.rs::archive_item` 按该 agent 的归档接口写好）；该 agent 不支持归档时为 `null`（不显示该项）。
 */
archive: RowArchive | null, 
/**
 * 行上的 agent 小标签（面向用户的名称）；默认 agent 时为 `null`。
 */
agentTag: Words | null, 
/**
 * 本被筛掉、只为挂住分叉子会话才带上的父会话（界面淡色显示）。
 */
context?: true, 
/**
 * 排序键（`activity` 为最后活动时刻，`created` 为开始时刻；毫秒）。
 */
at: number, atText: Words, sectionText: Words, spanText: Words, 
/**
 * 请求的目标机器（与请求参数 `origin` 是同一个机器名；本机为字面量 `"<local>"`）。
 */
origin: Machine, 
/**
 * 这一行的项目目录能否在请求端打开（由 `face_core::history_asks::reveal_of` 判定）。
 */
reveal: boolean, 
/**
 * 删除确认的正文（由 `face_core::history_asks::delete_ask` 写好）。
 */
deleteAsk: Words, };
type HistorySearchReq = { 
/**
 * 搜索词（不分大小写，子串）。
 */
query: string, 
/**
 * 同时搜索工具调用与结果。
 */
include_tools?: boolean, 
/**
 * 只搜索某一类：用户消息 · agent 的回答 · agent 回报；缺省时为全部。
 */
scope?: SearchScope, 
/**
 * 只要最近几天的（同列表的 `within_days`）：该机器按自己的时钟换算成时刻。
 */
within_days?: number, 
/**
 * 全局片段上限（超出的部分照样计入 `moreHits`）。
 */
limit?: number, 
/**
 * 只匹配会话标题与第一句（不搜索内容）。
 */
titles?: boolean, 
/**
 * 只要命中会话的前几行（按最近优先排序，从 1 起）；给了它或 `after` 时响应带 `page`。只有单台 `history-search` 接受，多台合并的不接受。
 */
session_limit?: number, 
/**
 * 续页：原样传回上一页的 `page.next`。
 */
after?: number, };
type HistorySort = "activity" | "created";
type Inl = string | InlNode;
type InlNode = { "t": "b", k: Array<Inl>, } | { "t": "i", k: Array<Inl>, } | { "t": "del", k: Array<Inl>, } | { "t": "c", x: string, } | { "t": "m", tex: string, m: MathBox | null, } | { "t": "a", href: string, k: Array<Inl>, } | { "t": "img", src: string, alt: string, } | { "t": "br" } | { "t": "fn", n: number, } | { "t": "ref", x: string, ids: Array<string>, label: string, };
type InputHolder = { 
/**
 * 是不是这次请求自报的那个前端。
 */
mine: boolean, 
/**
 * 显示文字（「输入在此处」·「输入在手机」…，由后端写好，前端原样显示）。
 */
said: string, };
type InputNow = { input: TermInput, };
type Landed = "started" | "in_place" | "running" | "idle" | "window";
type Launch = "managed" | "tmux" | "direct";
type LaunchedAccount = { name: string, configDir: string, 
/**
 * 该机器模型偏好表中这个账号对应的条目（没有时为 `null`）。
 */
model: string | null, };
type Life = { "is": "live", activity?: SessionActivity, } | { "is": "reconnectable" } | { "is": "ended", by?: string, } | { "is": "gone" } | { "is": "unclear" };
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
type LineRecord = { 
/**
 * agent 类型（注册表中该 agent 的 `kind`）。
 */
agent: AgentKind, 
/**
 * 这条记录在本会话中的标识：非空、会话内唯一（主线外列表、分叉、跳转都按它识别）。
 */
id: string, 
/**
 * 记录时刻（ISO-8601 原样）；记录中没有时省略。
 */
at?: string, 
/**
 * `at` 按查看端时钟写成的 `HH:MM`（输出时按请求 / 流带来的时区写入，后端 `wire::stamp::RecordExt::stamp`；界面原样显示、不换算）；没有时刻 / 无法解析时省略。
 */
timeText?: string, 
/**
 * `at` 的毫秒值（自 1970 起；输出时与钟面时间一起写入）：界面计算「两条记录之间的间隔」只用这个字段（统一的读取接口），不自行解析 `at`；无法解析时省略。
 */
atMs?: number, 
/**
 * 这条记录在消息流中的渲染形式（后端根据这条通用记录计算一次；界面据此显示，不再判断是否渲染）。
 */
draw: Draw, 
/**
 * 用户在这条记录中输入了内容（用户输入的文字 · 斜杠命令 · `!` 命令）：切换标签页的逻辑据此识别。
 */
human: boolean, } & ({ "t": "said", 
/**
 * 来源与要显示的正文（判定只在适配层）。
 */
who: UserText, blocks: Array<Block>, 
/**
 * 这条记录中每个工具结果的一句摘要（工具调用 id ⇒ [`StepResult`]）。没有时省略。
 */
results?: { [key in string]: StepResult }, 
/**
 * 这条记录自己的工作目录。
 */
cwd?: string, 
/**
 * 随这条消息发送的附件（由适配层从正文中识别，正文中对应的引用行已去掉；图片附件仍是 `blocks` 中的图片块）。没有时省略。
 */
attachments?: Array<Attachment>, } | { "t": "reply", blocks: Array<Block>, 
/**
 * agent 一侧自动写入的应答（不是模型生成的，不建卡片）。
 */
autoReply: boolean, 
/**
 * 工具调用 id ⇒ 卡片类型（普通工具卡片不列出）。
 */
cards?: { [key in string]: ToolCard }, 
/**
 * 工具调用 id ⇒ 一行可读说明。
 */
steps?: { [key in string]: ToolStep }, 
/**
 * 启动子运行的工具调用 ⇒ 标签与类别。
 */
runs?: { [key in string]: ChildRunTag }, 
/**
 * 这条记录是上游最终失败时写入的报错（报错正文在 `blocks` 的正文中）。不是时省略。
 */
error?: ReplyError, } | { "t": "retry", 
/**
 * 写好的一行（「{原因} · 重试 a/b · {钟面} 起」）：输出时按查看端的时区写入，界面原样显示。尚未输出时省略。
 * 整个重试序列的结果与完整说明另见会话事实 `retries[]`。
 */
text?: string, } | { "t": "title", text: string, by: TitleBy, } | { "t": "unread", why: UnreadWhy, 
/**
 * 该行自身声明的类型原文（标签，前端不得据此选取文字）；没有时为 `null`。
 */
type: string | null, 
/**
 * 写好的说明（`face_core::record::unread_text`）。
 */
text: string, 
/**
 * 始终为 `warn`。
 */
tone: "warn", 
/**
 * 原文截断到 [`EXCERPT_BYTES`]（按字符截断，不截半个字符）：供［复制详情］使用，前端原样显示、不解析。
 */
excerpt: string, 
/**
 * 合并的条数（适配层每行给 1）。
 */
count: number, });
type ListPage = { 
/**
 * 整张列表的项数（不只这一页）。
 */
total: number, 
/**
 * `true` 表示 `total` 是精确值；`false` 表示列表达到了后端保留的上限，更早的可能已丢弃，`total` 是下限。
 */
exact: boolean, 
/**
 * 下一页作为 `after` 传回的值（列表中的位置，从 0 起）；没有下一页时为 `null`。
 */
next: number | null, };
type LoginStartReq = { "kind": "account", agent?: AgentKind, account: string, } | { "kind": "mcp", agent: AgentKind, account: string | null, server: string, projectDir: string | null, };
type Machine = string;
type ManualFix = { command: string, args: LoginStartReq, };
type ManualItem = { "kind": "accountLogin", agent: AgentKind, account: string, said: string, fix: ManualFix, } | { "kind": "mcpLogin", 
/**
 * 所属账号；未设置账号的那一份为 `null`。
 */
account: string | null, server: string, scope: string, said: string, fix: ManualFix | null, 
/**
 * `fix` 为 `null` 时必有：为什么没有处理入口（写好的说明）；有 `fix` 时省略。
 */
why?: string, } | { "kind": "accountNoAgent", agent: string, account: string, said: string, go: string, fix: ManualFix | null, } | { "kind": "secretFile", said: string, fix: ManualFix | null, why?: string, } | { "kind": "ownFile", said: string, fix: ManualFix | null, why?: string, };
type MathBox = { w: number, h: number, d: number, items: Array<MathItem>, };
type MathItem = { "t": "g", f: string | null, u: number, x: number, y: number, s: number, } | { "t": "l", x: number, y: number, w: number, th: number, dash: boolean, } | { "t": "r", x: number, y: number, w: number, h: number, } | { "t": "p", x: number, y: number, fill: boolean, d: Array<MathPath>, };
type MathPath = { "t": "m", x: number, y: number, } | { "t": "l", x: number, y: number, } | { "t": "c", x1: number, y1: number, x2: number, y2: number, x: number, y: number, } | { "t": "q", x1: number, y1: number, x: number, y: number, } | { "t": "z" };
type MdAlign = "none" | "left" | "center" | "right";
type MdBlock = { "t": "p", k: Array<Inl>, } | { "t": "h", level: number, k: Array<Inl>, } | { "t": "code", lang: string | null, x: string, cont: boolean, } | { "t": "math", tex: string, m: MathBox | null, } | { "t": "list", start: number | null, tight: boolean, items: Array<MdItem>, } | { "t": "quote", blocks: Array<MdBlock>, } | { "t": "alert", kind: AlertKind, blocks: Array<MdBlock>, } | { "t": "table", align: Array<MdAlign>, head: Array<Array<Inl>>, rows: Array<Array<Array<Inl>>>, } | { "t": "rule" } | { "t": "notes", items: Array<MdNote>, };
type MdItem = { task: boolean | null, blocks: Array<MdBlock>, };
type MdNote = { n: number, blocks: Array<MdBlock>, };
type MemberFacts = { 
/**
 * 显示标题（改过的名称 ＞ 标题 ＞ 第一句 ＞ 列表中的「没名字」）。
 */
title: string, 
/**
 * 项目目录（列表中没有该会话时省略）。
 */
cwd: string | null, 
/**
 * 记录文件（resume 据此恢复；列表中没有时省略）。
 */
record: string | null, 
/**
 * 上次运行所用的账号（未记录时省略）。
 */
account: string | null, 
/**
 * 后台会话。
 */
bg: boolean, 
/**
 * 最后活动时刻（毫秒；列表中没有时省略）。
 */
at: number | null, };
type ModeSwitchResult = "done" | "unsure" | "refused" | "sent";
type Needs = { kind: NeedsKind, 
/**
 * 所等待的工具调用（工具名原样）；无法判定时为 `null`。
 */
tool: string | null, 
/**
 * 该调用的 id（记录中 `tool_use` 的 `id`）：界面据此把过程中的那一步显示为等待批准（文案表 `rsTurns.proc.awaitApprove` 条目）；无法判定时为 `null`。
 */
call: string | null, 
/**
 * 批准：该步的主参数（命令取能说明用意的那一段）；回答：问题原文第一行；计划 / 无法判定时为 `null`。
 */
what: string | null, 
/**
 * 写好的文字（等批准 · 等回答 · 需手动），前端原样显示。
 */
text: Words, 
/**
 * 固定条第一行（种类 ＋ 工具名：「等批准 · Bash」· 等批准 · 计划 · 等放行 · 联网 …，[`needs_head`]），前端原样显示；短格式字段是 `text`。
 */
head: Words, 
/**
 * 固定条中的等宽部分（批准 · 回答 · 放行带该步的主参数 / 问题；其他种类不带）时为 `null`。
 */
headCode: string | null, 
/**
 * 语气（始终为 `need`）。
 */
tone: Tone, 
/**
 * 处理顺序（小的先处理，前端只按它排序）：危险等级在高位（最上层的对话框先处理，再按危险等级），同一等级中等待越久值越小，
 * 不知道等待时长的排在该等级最后。计入的是生成这份结果时已等待的时长（在该机器的时钟上相减）；会话视图中的那一份按「不知道等待时长」的级别（视图固定不变）。
 */
rank: number, 
/**
 * 本次开始等待的时刻（毫秒，**该机器的时钟**）：pidfile 报告在等待时为它的 `statusUpdatedAt`；只根据挂起的待处理请求补出时为挂上的时刻。没有起点时为 `null`。
 * 固定值（视图与记录中是同一份，时钟走动不变）。前端的「已等待时长」＝（携带它的那份数据的 `sentAt` − 它）＋ 本机收到后经过的时间，不用本机时钟减它。
 */
sinceMs: number | null, 
/**
 * 该请求的处理方式（挂起的待处理请求，`control::sessions::asks`）：选项文字 · 样式 · 分段 · 是否需附言都已写好；没有挂起的请求 · 挂起的请求界面无法处理（只在后端 `agents::asks::Asked::manual` 一处判定，阻塞终端的那一种）时为 `null`，说明在 `manualText`。
 */
ask: NeedsAsk | null, 
/**
 * `ask` 为 `null` 时写好的说明（界面无法处理：「只能在终端里答」· 挂起的请求需在终端中处理时为「在终端中处理。」· 界面审批通道未接通的原因）；有 `ask` 时为 `null`。
 * **不变式**：`ask` 为 `null` ⇔ 该字段有文字；有 `ask` 时它的选项非空。两个字段只经 [`Needs::answer_with`] · [`Needs::manual`] 一起修改。
 */
manualText: Words | null, 
/**
 * 审批区块的标题：有 `ask` 时为 `head`，提问那一种再带题数（「{head} · n 题」）；没有 `ask` 时省略。前端原样显示。
 */
askHead?: Words, 
/**
 * 逐题显示端（手机抽屉）的标题：提问那一种为「{head} · {i}/n」，总题数已写好，题号留 `{i}` 占位符由前端填入（从 1 起）
 * （当前翻到哪一页是前端自己的状态）；其他种类 · 没有 `ask` 时省略。
 */
askPage?: Words, };
type NeedsAsk = { 
/**
 * 本次请求的 id（由后端分配，不是 agent 自己的）：回答时原样传回。
 */
id: string, 
/**
 * 种类（同 `needs.kind` 中的三种：approve · answer · plan）。
 */
kind: AskKind, 
/**
 * 工具名原样。
 */
tool: string, 
/**
 * 由子运行（agent）发出时为该运行 ＋ 写好的说明；主会话为 `null`。
 */
run: NeedsAskRun | null, 
/**
 * 一行摘要（命令中能说明用意的那一段 · 路径 · 第一道题）；无法确定时为 `null`。
 */
what: string | null, 
/**
 * 待批准内容的全文（命令全文 · 写入哪个文件及写入内容 · 计划原文），不截断。
 */
detail: string, 
/**
 * 可选的几项，已排序（「以后不再问」类选项不放在第一位）。
 */
choices: Array<NeedsChoice>, 
/**
 * 提问那一种的题目；其他种类为空。
 */
questions: Array<NeedsQuestion>, };
type NeedsAskRun = { 
/**
 * 该运行的 id（agent 给出的原样值）。
 */
id: string, 
/**
 * 请求方的说明（已写好）：名称（启动时的标签）· 类别（agent 给出的原样值，如 `general-purpose`），缺哪项就省略哪项；前端原样显示。
 */
text: Words, };
type NeedsCell = { id: string, label: string, };
type NeedsChoice = { 
/**
 * 回答时传回的词（闭集见 `control::sessions::asks::verdict_of`）。
 */
id: string, text: Words, 
/**
 * 显示样式（前端据此渲染，不按 id · 顺序 · 分段自行选择）。
 */
look: NeedsChoiceLook, 
/**
 * 是否需要附言：none · optional · required。
 */
note: NeedsNote, 
/**
 * 所在分段（前端据此分段，不按 id 识别；每段一行 / 一组）。
 */
row: NeedsChoiceRow, 
/**
 * 回答时是否带上各题的答案（`AnswerReq.picks`）：只有提交答案的按钮才带。
 */
picks: boolean, };
type NeedsChoiceLook = "main" | "danger" | "plain" | "ghost";
type NeedsChoiceRow = "main" | "hold";
type NeedsClock = { 
/**
 * 状态说明（「等批准 · {dur}」，种类字段是 `needs.text`）：桌面需手动浮层 · 手机需手动屏的那一行。
 */
text: Words, 
/**
 * 固定条第一行（「等批准 · Bash · {dur}」，种类字段是 `needs.head`）。
 */
head: Words, };
type NeedsItem = { "kind": "session", rank: number, 
/**
 * 该行实时走动的说明（[`NeedsClock`]）；不知道从何时开始等待（`needs.sinceMs` 为 `null`）时省略，前端原样显示 `needs.text`。
 */
clock?: NeedsClock, session: NeedsRow, } | { "kind": "plan", rank: number, workspace: string, slice: string, cell?: NeedsCell, } | { "kind": "manual", rank: number, manual: ManualItem, };
type NeedsKind = "approve" | "answer" | "plan" | "network" | "worker" | "goal" | "choose" | "unknown";
type NeedsNote = "none" | "optional" | "required";
type NeedsQuestion = { 
/**
 * `q0` · `q1` …（回答时 `picks` 以它为键）。
 */
id: string, text: string, 
/**
 * 题目标题，已写好（多选题带「多选」说明）；没有时为 `null`。
 */
head: string | null, multi: boolean, options: Array<NeedsQuestionOption>, 
/**
 * 始终为 `true`：每道题都允许填写自由文本（agent 对话框中的「Type something」）。
 */
other: boolean, };
type NeedsQuestionOption = { 
/**
 * `q0o0` …
 */
id: string, text: string, detail: string | null, };
type NeedsRow = { sid: string, 
/**
 * 会话的显示名称（同列表对应行的标题）。
 */
label: Words, needs: Needs, 
/**
 * 隐藏字段（照常列在这里：隐藏不影响需手动）；不隐藏时为 `null`（该字段始终存在）。
 */
hidden: Hidden | null, };
type NoArgs = Record<symbol, never>;
type Opened = { 
/**
 * 结果去向：`started` · `in_place` · `running` · `idle` · `window`。
 */
landed: Landed, 
/**
 * 所在的终端（tmux 会话名 · 托管终端的句柄；`window` 时为 `null`）。
 */
session: string | null, 
/**
 * 附加到的终端（由该机器按宿主写好：「tmux 会话「名」」·「托管终端「名」」）；不在终端中时省略。前端原样显示、不按宿主选择文字。
 */
at?: Words, 
/**
 * 要在终端中运行的命令行（由该机器渲染好）：`window` 时为启动会话的命令行（不运行就不会启动）或进入目录的命令行；其余情况为附加到该 tmux 会话的命令行。
 */
line: string | null, 
/**
 * 恢复 / 附加时为该会话；新建时为预先确定的 sid（该 agent 类型不支持预先指定时为 `null`）。
 */
sid: string | null, 
/**
 * 启动的 agent 类型（附加时不启动 agent，为 `null`）。
 */
agent: AgentKind | null, 
/**
 * 启动目录（`~` 已按该机器的家目录展开；打开窗口时的起始目录、识别报到都使用它；附加到已有 shell 时为 `null`）。
 */
cwd: string | null, 
/**
 * 实际使用的账号（账号 0 / 未指定 / 未另行启动时为 `null`）。
 */
account: LaunchedAccount | null, 
/**
 * 该机器附带的说明（例如匹配到多个运行中的会话、附加了第一个）；没有时为 `null`。
 */
note: string | null, 
/**
 * 第一句消息的发送结果（同 `terminal-input` 的响应）；未提供第一句时为 `null`。第一句作为启动参数传给 agent 时，启动成功即视为已送达（启动失败则整条命令失败，不会到这里）。
 */
prompt: Sent | null, 
/**
 * 启动了 agent（或打开窗口运行命令行即启动）时为等待其报到的请求（`session-arrive` 的请求参数，原样传回）；未启动时为 `null`。
 */
arrival: ArriveAsk | null, };
type PlanTitle = { 
/**
 * 等待批准。
 */
waiting: string, 
/**
 * 已批准。
 */
approved: string, 
/**
 * 未批准（继续规划）。
 */
kept: string, };
type ProfileAccountPick = { "kind": "account", name: string, } | { "kind": "base" };
type ProfileChildren = "reparent" | "cascade";
type ProfileCwdCase = { at: string, to: string, };
type ProfileForm = { name: string, from: string | null, account: ProfileAccountPick | null, tmux: ProfileTmuxPick | null, cwdIf: Array<ProfileCwdCase> | null, cwd: string | null, agent: string | null, 
/**
 * 交给 agent 的那串（一格文本，写法同 shell：空白分词、引号里原样）。
 */
args: string | null, launcher: string | null, tmuxSize: string | null, detach: boolean, 
/**
 * 标签页：显示 / 隐藏（`null` ＝ 继承）。
 */
tab: Tab | null, 
/**
 * 起出来的会话进哪个标签页组（`null` ＝ 继承）。
 */
tabGroup: string | null, 
/**
 * 开口那句：落在 tmux 里起新会话时交给 agent（`null` ＝ 继承）。
 */
say: string | null, };
type ProfileOp = { "op": "set", was: string | null, form: ProfileForm, } | { "op": "remove", name: string, children?: ProfileChildren, } | { "op": "saveSet", was: string | null, set: SetEdit, } | { "op": "removeSet", name: string, };
type ProfileSlotId = "account" | "tmux" | "cwdIf" | "cwd" | "agent" | "args" | "launcher" | "tmuxSize" | "detach" | "tab" | "tabGroup" | "say";
type ProfileTmuxMode = "auto" | "fixed" | "base" | "hosted";
type ProfileTmuxPick = { mode: ProfileTmuxMode, name: string, };
type PsExecPolicy = { host: PsHost, 
/**
 * 生效那一档的原词（`Get-ExecutionPolicy`）；问不到 ⇒ `None`，原因词在 `error`。
 */
effective: string | null, 
/**
 * 按这一档，这一代会不会加载本地、未签名的 profile；说不清 ⇒ `None`。
 */
loads: boolean | null, 
/**
 * 组策略（`MachinePolicy` / `UserPolicy`）钉着 ⇒ 改当前用户那一档没用。
 */
groupPolicy: boolean, 
/**
 * 问不到的原因词（原因词闭集里的一个；PowerShell / 系统的原话只记一行日志，不随应答走）。
 */
error: string | null, };
type PsHost = "powershell" | "pwsh";
type QueueItem = { 
/**
 * 所属机器分配的序号（放入队列时分配，按到达顺序）。顺序只看它。
 */
seq?: number, 
/**
 * 发送端给出的唯一 id（用于重发去重）。
 */
id: string, 
/**
 * 发送端。
 */
end: string, 
/**
 * 消息文字。
 */
text: string, 
/**
 * 随这条消息发送的附件编号（`session-attachment-commit` 返回的，按顺序）；没有时省略。
 */
attachments?: Array<string>, 
/**
 * 这条消息是对已发送消息的编辑（发送时选择的回退方式）：投递时先回退到那条消息之前再发送它；普通消息时省略。
 */
rewind?: Rewind, state: "queued" | "handed" | "undelivered", 
/**
 * 这条消息当前在等待什么，由会话所在机器写好（发送中 · 等确认 · 等回答 · 回答后发送 · 未送达会话 · {原因}；与回执说明相同）：
 * 不写序位、不写发送端；各端原样显示，不按 `state` 自行选择文字。
 */
said: string, };
type QueueList = { items: Array<QueueItem>, 
/**
 * 最近在会话记录中识别到的几条消息的 id（包括已送达后被撤回的；先识别到的在前，只保留最近几条）。出现在 `sent` 中表示该消息已出队、
 * 消息流中已有对应记录，两端据此收起待发送项（与收到回执的结果相同）。
 */
sent: Array<string>, };
type ReadRow = { 
/**
 * 这一行（含 `\n`）之后那个字节的偏移；不以 `\n` 结尾的残尾为 `null`。
 */
end: number | null, 
/**
 * 这一行正文的摘要（[`line_hash`]；64 位，经 JSON 数字传输会损失精度，只用于比较是否相等）。
 */
hash: number, 
/**
 * 通用记录（缺省 ＝ 不进入界面，但仍占用行号）。输出端的声明可能裁剪过字段（`faces/project.rs`），因此是原样的 JSON 值。
 */
record?: LineRecord, 
/**
 * 该行记录的工作目录（只在有记录时带上）。
 */
cwd?: string, 
/**
 * 已启用的插件读取记录时为这一行附加的字段（[`cells::RecordCell`]；没有时不出现）。
 */
cells?: Array<RecordCell>, };
type RecordCell = { "plugin": "translate", "cells": Array<TranslateCell> };
type RecordLine = { 
/**
 * 这份记录所属的会话（由该 agent 按路径识别）。
 */
session_id: string, 
/**
 * 该记录的路径。
 */
path: string, 
/**
 * 行号（可计行，从 0 起）。
 */
seq: number, 
/**
 * 这一行（含 `\n`）之后那个字节；相邻的无法识别行合并为这一条时 ＝ 最后一行之后。不以 `\n` 结尾的残尾为 `null`。
 */
end: number | null, 
/**
 * 该行记录的工作目录；没有时为 `null`。
 */
cwd: string | null, 
/**
 * 通用记录。输出端的声明可能裁剪过字段（`faces/project.rs`），因此是原样的 JSON 值。
 */
record: LineRecord, 
/**
 * 已启用的插件读取记录时为这一行附加的字段（同 [`ReadRow::cells`]）。
 */
cells?: Array<RecordCell>, };
type Refused = "not_yours" | "not_managed" | "other_windows" | "not_known" | "ambiguous" | "ended" | "screen_changed" | "waiting" | "held_elsewhere" | "host_outdated";
type ReplyError = { 
/**
 * HTTP 状态码（只有 HTTP 类错误才有）。
 */
status?: number, 
/**
 * 报错卡片标题行的说明（「本轮中断 · {原因}」，在生成记录时写入；界面原样显示）。
 */
title: string, };
type ResultKind = "launched" | "handback";
type ResumeWith = { model?: string, permissionMode?: string, end: number, };
type Rewind = { 
/**
 * 被编辑的消息在记录中的 id（`history-user-inputs` 对应行的 `uuid`）：回退到它之前，改好的消息放在它原来的位置。
 */
to: string, how: "conversation" | "code_and_conversation", when: "after_turn" | "now", };
type RowArchive = { 
/**
 * 已归档时点击为取消归档；未归档时点击为归档。
 */
archived: boolean, label: Words, failed: Words, };
type RowEdit = { cwd: string, alias: string, n: number, tabGroup: string | null, };
type SaidPart = { text: string, 
/**
 * 这一段折叠显示（[`TextFold`]）；正常排版时省略。
 */
fold?: TextFold, };
type SearchHit = { 
/**
 * 消息 uuid：打开查看器后据此滚动定位、高亮。
 */
uuid: string, 
/**
 * 发言方（由该机器写好的词：用户 · agent 名 · 工具 · agent 回报），前端原样显示。
 */
who: string, before: string, matched: string, after: string, 
/**
 * 它所属的工具调用卡片（调用 id，同会话内查找的 `tool`）；缺省时属于它自己的卡片。
 */
tool?: string, 
/**
 * 该记录行在记录文件中的起始位置（字节；作为 `history-read` 的 `offset` 传入即从这里读起）。
 */
offset: number, 
/**
 * 该记录的行号（与实时行的 `seq` 同一个空间；打开查看器后据此物化、按 `uuid` 查找卡片）。
 */
line: number, };
type SearchScope = "user" | "assistant" | "report";
type SeenAt = { 
/**
 * 记录的时刻（毫秒）。
 */
atMs: number, 
/**
 * 「采样于 12:03」（后端按文案表与该机器的时钟生成）。
 */
said: Words, };
type Sent = { 
/**
 * 结果。
 */
result: SentResult, 
/**
 * `refused` 的原因。
 */
why?: Refused, 
/**
 * `refused` 的原因说明（由后端写好；其他地方可直接引用它作为原因）。
 */
said?: string, 
/**
 * 结果的完整说明（已送达 · 被拒 · 送达未知；由后端写好，前端原样显示、不拼接）。
 */
note: string, 
/**
 * `screen_changed` 时带的新指纹。
 */
screen?: string, 
/**
 * 该结果之后前端可执行的下一步（后端根据结果与原因判定，前端原样显示、不按 `why` 自行选择）；没有时不带该字段。
 */
acts?: Array<SentAct>, };
type SentAct = "retry" | "recapture" | "relist";
type SentResult = "delivered" | "unsure" | "refused";
type SessionActivity = "working" | "needs_you" | "idle" | "background_work";
type SessionCan = { 
/**
 * 关闭其标签页。
 */
close: CanClose, 
/**
 * 恢复（启动一个新进程继续该记录）。
 */
resume: Allow, 
/**
 * 前置：将其所在的外部终端窗口切换到前台（标签页行末 ↗ · 右键菜单 · 会话头部 · 快捷键）。运行中 · 正在读取记录 · 程序已退出但 tmux 会话仍在 ⇒ 可以，
 * 与宿主类型无关（本机会话与远程会话相同：远程会话的窗口是查看端上运行 ssh 的终端）；查看端的桌面端能否前置窗口由其自行判断，不在此处表达。
 */
front: Allow, 
/**
 * 在终端里打开：另开一个终端窗口附加到其所在的终端（tmux 会话 · 托管终端）。不在宿主中 · 所在位置未知（终端列表中没有运行它的行）·
 * 已结束 · pidfile 表明无法附加 ⇒ 不可以。
 */
attach: Allow, 
/**
 * 查看其终端：在查看端打开其终端页（桌面底部抽屉 · 手机终端屏幕），见 [`CanView`]。
 */
view: CanView, 
/**
 * 程序已退出、tmux 会话仍在 ⇒ 附加到会话。
 */
reattach: Allow, 
/**
 * 换模型（`session-model`）。
 */
model: Allow, 
/**
 * 切换权限模式（`session-permission`）。
 */
permission: Allow, 
/**
 * 停止当前轮次（向该会话发送 Esc）：只在一轮正在运行时可用。
 */
stop: Allow, 
/**
 * 发送消息（消息流下方的输入框，`session-queue-put`）：在终端宿主中运行 · 目标机器不可见（进入待发送队列）· 已结束但可恢复（先恢复再发送）⇒ 可以，
 * `hint` 为输入框的占位文本；不在任何宿主中（非 cc-monitor 启动的）· 程序已退出 · 记录已不存在 · 未知 ⇒ 不可以，`why` 已生成。界面原样显示，不另行判断。
 */
say: CanSay, 
/**
 * 结束会话（右键菜单 · 多选 · 终端列表 · 占位页使用同一个确认对话框，提交 `sessions-stop`）：运行中且在终端宿主中（无法判断所在位置 ⇒ 提交后由目标机器确认）·
 * 程序已退出但 tmux 会话仍在 ⇒ 可以；不在任何宿主中 · 已结束 · 记录已不存在 · 未知 · 不可见 ⇒ 不可以，`why` 已生成。
 */
end: Allow, };
type SessionDot = "running" | "asks" | "needs-you" | "background" | "idle" | "exited" | "ended" | "gone" | "unknown";
type SessionFace = { dot: SessionDot, 
/**
 * 该会话的生命周期状态（当前活动只存在于「运行中」分支）。
 */
life: Life, 
/**
 * 目标机器不可见时仍然有效（已结束 · 记录已不存在）。
 */
settled: boolean, 
/**
 * 短名称（运行中 · 需手动 · 已结束 …）。
 */
name: Words, 
/**
 * 悬停文本。
 */
tip: Words, 
/**
 * 状态文本（静态文本，不含时长）：运行中且记录可读 ⇒ 目标机器按记录生成（正在执行的步骤 · 等待的类型 · 后台状态说明 …）；否则为该状态的固定文本。
 */
line: Words, 
/**
 * 动态计时部分（同一句文本，时长部分保留 `{dur}` ＋ 起点，由出口按当前时刻填入）；没有 ⇒ 不上线，使用 `line`。
 */
clock?: FactsClock, 
/**
 * 悬停卡片文本（等待中 ⇒ 等待的步骤 · 运行中 ⇒ 当前步骤 · 空闲 / 后台 ⇒ 最后一条消息）；没有 ⇒ 不上线。
 */
peek?: Words, tone: Tone, 
/**
 * 监控面板 · 组内的排序（小的在前）：等待用户 0 · 工作中 1 · 后台 2 · 空闲 / 未知 3 · Claude 已退出 4 · 已结束 / 记录已不存在 5。
 */
order: number, can: SessionCan, 
/**
 * 运行时使用账号库中的哪个账号：目标机器后端在发送 `session_added` 时读取会话进程环境判断一次，该会话之后的视图数据（含离开「运行中」后的）都携带它。
 * 该 agent 类型没有账号库 · 无法判断 · 非实时读取的视图数据（列表行 · 需手动处理行 · 会话关系）⇒ 不上线。
 */
account?: string, 
/**
 * 等待中的请求（格式同会话信息的 `needs`）：只经状态文本的生成入口（后端 `saying`）填写，界面据此显示回答区块；
 * 携带它 ⇒ 状态点为等待用户（待处理请求 · 需手动处理）。其他状态 · 不经状态文本生成的视图数据（列表行 · 终端面板 · 目标机器不可见时的数据）⇒ 不上线。
 */
needs?: Needs, 
/**
 * 上一条请求的结束方式（格式同会话信息的 `askEnd`，`id` 指明是哪一条）：只经后端 `ended` 入口填写（运行中会话的视图数据，与 `needs` 同时到达），
 * 界面据此显示回答区块的结束行。该会话尚无已结束的请求 · 又有新的挂起请求 · 不经运行中会话构造的视图数据（列表行 · 终端面板 · 目标机器不可见时的数据）⇒ 不上线。
 */
askEnd?: AskEnd, 
/**
 * 目标机器写出携带该视图数据的帧的时刻（目标机器时钟，毫秒）：只在写出会话三种帧时标记（后端 `wire::FrameExit::stamp_at`）；
 * 接收端（本机后端接收其他机器的 · 手机核心）据此将视图数据中目标机器的时刻换算为本机时间基准并去掉它（[`Frame::received_at`]），出口不读取它。后端内部传递的 · 响应中的视图数据 ⇒ 不上线。
 */
sentAt?: number, 
/**
 * 机器标签：其他机器的会话 ⇒ 该机器的名称（机器表中的键）；本机后端自己构造的视图数据 ⇒ 不上线。只经后端 `wire::stamp::Received::from_machine`
 * 标记：本机后端接收其他机器的会话三种帧时 · 该机器断开后转为未知状态的视图数据转发之前（`control::feeds`）。出口据此显示机器标签，不按来源区分本机与远程；
 * 尚未收到视图数据的标签页不显示。
 */
machine?: string, };
type SessionItem = { machine: Machine, sid: Sid, };
type SessionOutcome = { 
/**
 * 哪台机器（单跳响应中为它自己 ⇒ 本机；本机汇总时替换为该项所属的机器）。
 */
machine: Machine, sid: Sid, outcome: SessionState, 
/**
 * 跳过 / 失败的原因码（用于选择按钮）；成功 ⇒ `null`。
 */
why: string | null, 
/**
 * 该机器生成的说明；成功 ⇒ `null`。
 */
said: string | null, 
/**
 * 失败项的可复制详情（代码 ＋ 原始错误信息；其他情况 ⇒ 空串）。
 */
copyDetail: string, 
/**
 * 该机器生成的显示名（项目 ＋ 名字）。
 */
title: string, 
/**
 * 所在的终端会话。
 */
session: string | null, };
type SessionState = "done" | "skipped" | "failed" | "unsure";
type SessionsBatchReq = { op: SessionsOp, 
/**
 * 各项（1–64 个，按选中顺序）。
 */
items: Array<SessionItem>, 
/**
 * 前端自报身份（「哪个前端的会话」这一维度，同 `terminal-end`）。
 */
client?: string, };
type SessionsOp = "stop" | { "start": { run: Launch, } } | { "move": { join?: HereGroup | null, leave?: string | null, } } | "pin" | "unpin";
type SetEdit = { name: string, rows: Array<RowEdit>, };
type Sid = string;
type SidsReq = { 
/**
 * 那几个会话（1–64 个，不重复）。
 */
sids: Array<Sid>, 
/**
 * 自报的前端（「哪个前端的会话」那一维，同 `terminal-end`）。
 */
client?: string, };
type Speaker = { "kind": "human" } | { "kind": "slashCommand", name: string, args: string, } | { "kind": "bashInput", command: string, } | { "kind": "bashOutput", stdout: string, stderr: string, 
/**
 * 两份输出各自是否折叠（[`TextFold`]，按去掉两端空白后的行数）；不折叠时省略。
 */
stdoutFold?: TextFold, stderrFold?: TextFold, } | { "kind": "commandOutput" } | { "kind": "taskNotification", taskId?: string, status?: string, summary?: string, toolUseId?: string, 
/**
 * 结束方式（各 agent 的状态词由适配层转换，只在一处转换）；状态词无法识别 · 未写明时省略。
 */
end?: TaskEnd, 
/**
 * 写好的一行（「后台任务 {做的事} {结束方式} · {钟面}」）：输出时按查看端的时区写入，界面原样显示。
 */
row?: string, } | { "kind": "agentMessage", from?: string, name?: string, handback: boolean, 
/**
 * 正文已解析的块树；两端按树排版。没有正文时省略。
 */
doc?: Doc, } | { "kind": "peerSession", from?: string, 
/**
 * 正文已解析的块树；两端按树排版。没有正文时省略。
 */
doc?: Doc, 
/**
 * 来信条标题行的说明（「会话「{from}」」，在生成记录时写入；界面原样显示）。尚未生成记录时省略。
 */
title?: string, } | { "kind": "coordinator", 
/**
 * 正文已解析的块树；两端按树排版。没有正文时省略。
 */
doc?: Doc, } | { "kind": "agentTask" } | { "kind": "system", 
/**
 * 注入的原文（已去掉两端空白）；该 agent 无法提供时省略。只随记录结果传给界面，不写入日志。
 */
body?: string, } | { "kind": "compactSummary", 
/**
 * 该卡片折叠时的标题（「上下文已压缩 · 摘要 n 字 · 钟面」）：输出时按查看端的时区写入（`wire::stamp`），解析层不写入时省略。界面原样显示。
 */
titleText?: string, } | { "kind": "interrupt" } | { "kind": "toolResult" };
type StepAsk = { "kind": "questions", questions: Array<AskQuestion>, } | { "kind": "plan", doc: Doc, title: PlanTitle, };
type StepBody = { "kind": "changes", diff: LineDiff, } | { "kind": "command", line: string, };
type StepResult = { 
/**
 * 成功（`false` ＝ 失败或被拒）。
 */
ok: boolean, 
/**
 * 用户未批准这一步（在批准框中选了「否」/ 计划未批准）。只在 `ok == false` 时可能为真。
 */
rejected?: boolean, 
/**
 * 读取的行数（读文件）/ 输出的行数（命令）/ 命中的行数（搜索）。
 */
lines?: number, 
/**
 * 改动：新增几行 · 删除几行。
 */
added?: number, removed?: number, 
/**
 * 命中的文件数（搜索 / 列出文件）。
 */
files?: number, 
/**
 * 提问 / 计划的结果（B7）：已批准 · 选了哪几项。未批准时为 `rejected`。
 */
answer?: Answer, 
/**
 * 命令失败时的退出码（结果中写明才有）。
 */
exitCode?: number, 
/**
 * 失败步骤的结尾说明（「退出码 N」/「出错」，由后端 `step_clock::said` 写入）：结果块标题原样显示；未失败时省略。
 */
error?: string, 
/**
 * 这次改动涉及的文件（结果中写明的路径，原样）。只有修改文件类的结果才有。
 */
file?: string, 
/**
 * 这次改动计算出的行差（按结果中的逐段改动，带真实行号；[`LineDiff`]）。新建整个文件 · 没有改动 · 一段也放不下时省略，
 * 两端渲染调用参数中的那一份（[`StepBody::Changes`]）。
 */
patch?: LineDiff, 
/**
 * 过程行右侧的说明（只在后端 `step_clock::said` 一处写入；适配层传入时为空）：改动 `+38 −6` · 读取了几行（只限读文件类）· 几个文件 ·
 * 失败 · 未批准 · 提问 / 计划的回答（已选「…」· 已批准）；都不适用时为空串。匹配到调用时刻时，失败 · 都不适用的步骤
 * 附带该步用时；匹配不到时使用不带用时的格式。
 */
text: string, 
/**
 * 结果的首行预览：第一条非空行、去掉两端空白、最多 60 个字符，截断时以「…」结尾；界面不再截断。结果为空时省略。
 */
preview?: string, 
/**
 * 结果正文的字符数（按字符计，与预览使用同一份正文）：启动子运行的卡片显示「返回结果 · N 字」时读取它（输出端省略正文后仍保留）。结果为空时省略。
 */
chars?: number, 
/**
 * 启动子运行的调用所得结果的类型（[`ResultKind`]）：启动卡片据此渲染（回执不显示「返回结果」）。不是启动子运行的结果时省略。
 */
kind?: ResultKind, 
/**
 * 启动卡片折叠时的「返回结果 · N 字」说明（由后端 `step_clock::said` 写入）：只有返回结果那一种（`kind` 为 `handback`）才有，其他时省略。
 */
resultText?: string, };
type SyncHead<H> = { total: number, info: H, };
type SyncHeld = string;
type SyncPatch<H, T> = { held: SyncHeld, whole: boolean, same: boolean, order: Array<string> | null, up: { [key in string]: T }, head: SyncHead<H> | null, 
/**
 * 该响应在目标机器上的采样时间（时刻 ＋ 已生成的「采样于 …」）：不计入摘要（每次查询都是当前时刻，计入后就永远无法返回 `same`），`same` 响应也携带；
 * 离线时客户端原样显示。只有填写它的集合携带（目前是 `files-ls`，由文件窗口的断线提示条读取），其他集合省略。
 */
seen?: SeenAt, };
type SyncRange = { from: number, limit: number, };
type Tab = "show" | "hide";
type TaskEnd = "done" | "failed" | "stopped";
type TermInput = { "kind": "shared" } | { "kind": "held", holder: InputHolder, };
type TermOpen = { "kind": "attach", terminal?: string, } | { "kind": "resume" };
type TerminalHoldReq = { 
/**
 * 名单里的不透明句柄（托管那一形）。
 */
terminal: string, 
/**
 * 自报的前端（`desktop` · `mobile`；缺省按桌面）。
 */
client?: string, };
type TerminalHost = "tmux" | "managed";
type TextFold = { shown: number, total: number, more: string, };
type TitleBy = "agent" | "user";
type Tone = "plain" | "fail" | "now" | "need" | "warn" | "busy" | "offline";
type ToolCard = "agent" | "interactive" | "diff" | "md" | "command";
type ToolStep = { 
/**
 * 工具名（原样）。
 */
tool: string, 
/**
 * 主参数（命令 · 路径 · 搜索词 · 网址 · 任务说明）：一行（换行替换为空格），最多 200 个字符，截断时以「…」结尾；界面不再截断。无法识别主参数时省略。
 */
arg?: string, 
/**
 * 主参数是否为路径（界面的「中间省略」与「打开文件」据此判断）。
 */
path?: boolean, 
/**
 * 说明（例如命令的注释）。
 */
note?: string, 
/**
 * 这一步涉及的文件：原样的绝对路径（界面的「在文件窗口中定位」据此）；不是路径 · 相对路径时省略。
 */
file?: string, 
/**
 * 展开时渲染的内容（改动 · 命令）；没有时界面按原文渲染参数。
 */
body?: StepBody, 
/**
 * 该 agent 是否识别这个工具（`false` 时界面显示问号并给出原文）。
 */
known: boolean, 
/**
 * 无法识别的工具：结果到达后右侧的说明（「未识别结果」）；可识别时省略（使用结果的说明）。
 */
text?: string, 
/**
 * 提问 / 计划卡片的渲染内容（从参数中读出，属于各 agent 的格式知识）：界面只按该字段构建卡片，不识别参数结构。
 * 不是这两类、或参数结构不对时省略（界面渲染普通工具卡片）。
 */
ask?: StepAsk, };
type TranslateAt = { "t": "prose", b: number, s: number, };
type TranslateCell = { id: string, at: TranslateAt, state: CellState, };
type UnreadWhy = "unknownType" | "parseFailed";
type UserText = { speaker: Speaker, 
/**
 * 要显示的正文（已去掉注入、已 trim）：用户消息 · 压缩摘要 · 分派给子 agent 的任务；其他来源为空串。
 * 粘贴块的标记原样保留（编辑这条消息时据此还原）；显示时按 `parts`。
 */
text: string, 
/**
 * `text` 切分好的段（由 `face_core::record` 切分）：有时两端逐段排版、不再看 `text`；省略时 `text` 整段排版、不折叠。
 * 用户粘贴的块单独成段（标记与两端的换行已去掉）；分派任务的段落过长时附带折叠方式。
 */
parts?: Array<SaidPart>, };
type Words = string;
```

## 部分命令的请求与响应类型

### `session-fork` 的响应（另带 `launch` 字段）

#### `ForkReq`

`session-fork` 的入参：从 `sid` 那条会话的 `uuid` 那条消息处分叉。

| 字段 | 类型 | 说明 |
|---|---|---|
| `sid` | string | 源会话 id（只收 sid、不收路径：按 sid 在记录树里找那份文件） |
| `uuid` | string | 从哪条消息处分叉 |

#### `Forked`

`session-fork` 的回包。

| 字段 | 类型 | 说明 |
|---|---|---|
| `sessionId` | string | 新会话的 id |
| `jsonlPath` | string | 新会话的落点（源文件同目录，`O_EXCL` 新建：撞了就失败，绝不覆盖） |
| `launch` | Launch | 起分叉出来的新会话要的三格 |

### `history-list` 与全文搜索每一行的「可执行操作」

### 骨架索引的一行（`history-index` 的 `rows` 打包之前）

#### `IndexRow`

骨架索引的一行：**位置 ＋ 身份 ＋ 宽度无关料**（第一格 · `§2.5b 路 D`）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `o` | number | 行起点字节偏移（绝对，0-based）—— 按需取正文就是 `[o, o+n)` |
| `n` | number | 行字节长（**含**结尾 `\n`） |
| `t` | RecordClass? | 这一行翻成的那条通用记录的类（`said` · `reply` · `retry` · `title` · `unread`，与读正文时那条记录的 `t` 同一个词）；不进界面（元数据 · 解析不出）⇒ 省略 |
| `u` | string? | 只在用户输入那张小表里带；扫描图按它认一条记录在第几轮） |
| `sc` | bool? | 这条记录属于某个子运行（适配层 `RecordFace::run_of` 答得出） |
| `dr` | Draw? | 画成哪一形（就是那条通用记录的 `draw`）；不画 ⇒ 省略 |
| `hu` | bool? | 人在这条里说了话（就是那条通用记录的 `human`） |
| `ch` | number? | 正文字符数（**代码块之外**；Unicode 标量计，不含换行） |
| `cj` | number? | 其中 CJK/全宽字符数（口径 = `height-estimate.ts::factLines` 的码点 `> 0x2E80`） |
| `pl` | number? | 正文**非空**硬行数（代码块之外） |
| `cb` | number? | 围栏代码块数（```` ``` ```` / `~~~` 开合一对算一个；没合上的算到文末）。 |
| `cl` | number? | 代码块内总行数 |
| `fd` | number? | 折叠单元数：`tool_use` / `tool_result` / `thinking` / `redacted_thinking` / `image` 块 |
| `x` | string? | 这一行是一条**用户输入**（大纲的一项）⇒ 它的摘要；不是 ⇒ 省略 |
| `ts` | string? | 同上那一行的 `timestamp`（空串 ⇒ 省略；清单那边的空串 == 这里缺席） |

### `history-record` 的响应

#### `RecordProbe`

`record_in` 的答案。

| 字段 | 类型 | 说明 |
|---|---|---|
| `present` | bool | 那条会话的记录在这台找得到（哪一家的都算） |
| `root` | string | 找到 ⇒ 那份所在的记录根；找不到 ⇒ 查的那棵记录树的根 |
