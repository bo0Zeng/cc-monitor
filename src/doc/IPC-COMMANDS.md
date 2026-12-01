<!-- 生成物，勿手改：由 tests/backend/protocol_doc_gen.rs 从代码生成。重新生成：在 src/backend 下运行 cargo test --lib -- protocol_doc_gen，再运行 bash tests/scripts/bless-golden.sh 拷回 -->

# 协议参考（帧 · 命令目录 · CLI · 冻结字段）

总述（传输 · 信封 · 握手 · 冻结字段）见 [IPC-PROTOCOL.md](IPC-PROTOCOL.md)；本页逐字段列出各帧，命令按功能分文件（见第 4 节的目录）。

## 1. 出方向帧

每一帧是一行 JSON，`kind` 为下面的小标题。`?` 表示可省略（省略即不含该字段，而不是 `null`）。

### `hello`

握手：连接建立后目标机器发送的第一帧。

| 字段 | 类型 | 说明 |
|---|---|---|
| `build_id` | string | 该后端二进制的标识（`BUILD_ID`）；是否替换后端据此判断 |
| `host_arch` | string | 该机器的架构（`x86_64` / `aarch64` …） |
| `version` | string? | 该后端所属的版本（仓库根目录 `package.json` 的 `version`）；机器页显示的版本号即为它 |
| `commands` | [string]? | 该后端接受的入方向命令；空 ⇒ 不读取命令 |
| `unavailable` | [Unavailable]? | 可接收但该机器无法执行的命令及原因（见 `Unavailable`）；空 ＝ 没有确定无法执行的命令 |
| `host_env` | {string: string}? | 启动它的宿主进程传入的环境变量，原样回显（`{名: 值}`，变量列表在后端 `wire::HOST_ECHO_ENVS`） |
| `shapes` | {string: string}? | typed 命令的形状指纹 `{命令: 8 位十六进制}`（`crate::shapes::SHAPES`） |
| `frames` | {string: string}? | 每种帧（`hello` 除外）的形状指纹 `{kind: 8 位十六进制}`（`crate::frame_shapes::FRAMES`） |
| `features` | [FeatureState]? | 该机器编译进来的每个插件当前是否启用（`crate::machines::features::FeatureState`）：两端据此显示入口 |

### `line`

会话记录中的一行 —— 携带的是**视图数据**：该行在界面中的表示（`record`，缺失 ＝ 不进入界面、仍占用序号）与其自身的 `cwd`。

| 字段 | 类型 | 说明 |
|---|---|---|
| `session_id` | string | 会话 id |
| `path` | string | 该会话记录在目标机器上的绝对路径 |
| `seq` | number | 该行在本条流中的序号（按文件单调递增）；不是续传键，续传用 `byte_offset` |
| `record` | Record? | 该行的通用记录；缺失 ＝ 不进入界面、仍占用序号 |
| `cwd` | string? | 该记录自身的工作目录 |
| `byte_offset` | number? | 本行末尾（含 `\n`）在文件中的**累计原始字节 offset** ＝ 下一行的起点，两端据此续读：计 CRLF 的 `\r`、含 `\n`、残行不计；从 N 续读 ⇒ `tail -c +(N+1)` |
| `rid` | string? | 该行的核对键（由适配层提供；流的「开始」带同一个值） |
| `cells` | [RecordCell]? | 已启用的插件为该行附加的字段（`RecordCell`，同读取记录命令中各行的 `cells`）；没有 ⇒ 不上线 |

### `session_added`

A new session file appeared。

| 字段 | 类型 | 说明 |
|---|---|---|
| `sid` | string | 会话 id |
| `agent_kind` | string | 会话所属的 agent 类型（注册表中该类型的 kind：`"claude"` · `"codex"` …） |
| `background` | bool? | 是否为后台会话（不是用户在终端中交互的会话） |
| `cwd` | string? | pidfile 记录的 `cwd`：进程的启动目录（客户端用于确认「刚启动的会话已就绪」） |
| `project_dir` | string? | 会话的项目目录：会话的启动目录（标签页标题 · 打开工作目录 · 分组都使用它） |
| `name` | string? | pidfile 里的会话名 |
| `path` | string? | 可选字段（additive）：该会话 jsonl 在远程机器上的绝对路径（同一 sid 有多个文件时取 mtime 最新者）；发送 `session_added` 时尚未写入首行 ⇒ 缺失 |
| `face` | SessionFace | 发送 `session_added` 时该会话的完整视图数据 |
| `label` | Words |  |
| `title` | Words |  |
| `hidden` | Hidden? | 隐藏字段（不占用标签页）；不隐藏 ⇒ 不上线 |
| `container` | SessionContainer? | 该会话所在的容器（见 `SessionContainer`） |
| `pid` | number | 该 claude 进程的 **pid**（始终存在） |

### `session_primed`

该会话的记录已读取完成（`session_added` 之后的后台预读已完成）：从该帧起，其 `line` 帧从第 `lines` 行开始连续到达。

| 字段 | 类型 | 说明 |
|---|---|---|
| `sid` | string | 会话 id |
| `path` | string? | 已读取完成的记录文件（修改时间最新的那份） |
| `lines` | number? | 该记录当前的完整行数 L（之后第一帧 `line` 的 `seq` 即为它） |

### `session_status`

会话 status 变化（pidfile modify diff；CC 仅状态转换时重写，天然稀疏）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `sid` | string | 会话 id |
| `face` | SessionFace | 该会话当前的完整视图数据 |
| `label` | Words |  |
| `title` | Words |  |
| `path` | string? | 该会话的记录路径（同 `session_added` 中的对应字段）：在 `session_added` 之后才确定 · 换成了另一个文件 ⇒ 携带最新路径；未变化 ⇒ 不上线 |

### `session_left`

**会话离开「运行中」状态时发送的帧**（仅此一帧）：去向即 `face.life`（可重连 · 已结束· 记录已不存在）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `sid` | string | 会话 id |
| `face` | SessionFace | 离开「运行中」状态后该会话的完整视图数据（生命周期状态在 `face.life`） |

### `overflow`

该连接因拥塞丢弃过帧：目标机器生成的说明文本（只丢弃了行 · 会话状态已重新同步 · 两者都有）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `said` | Words | 说明文本 |

### `reply`

**入方向命令的响应**。

| 字段 | 类型 | 说明 |
|---|---|---|
| `id` | string | 回显请求的 `id` |
| `ok` | bool | 成功与否 |
| `code` | string? | 失败时的错误码（协议级或命令级） |
| `said` | string? | 失败时的显示文案（不含下层原始错误信息与错误码：它们写入 `detail`） |
| `detail` | string? | 失败时「复制详情」的文本行（时刻 · 机器 · 命令 · 错误码 · 原始错误信息），由后端生成、界面原样复制 |
| `data` | JSON? | 命令的返回值（如 `resolve` 的 CommandPlan） |

### `cancelled`

某个运行中的命令**已被取消**。

| 字段 | 类型 | 说明 |
|---|---|---|
| `id` | string | 被取消命令的 `id` |

### `changed`

**该机器上的某项数据已变化，客户端重新读取**：按主题（`Topic`，线上 `topic`）分变体，每个变体只包含该主题携带的字段。

- `topic: "accounts"` —— 账号清单
- `topic: "profiles"` —— 配置文件
- `topic: "quota"`，带 `body` QuotaRead? —— 额度记录（消息体 ＝ `quota-read` 的响应）
- `topic: "rotation"`，带 `key` string —— 某个会话的轮换（`key` ＝ sid）
- `topic: "rotation_strategies"`，带 `body` RotationStrategiesReply? —— 策略目录（消息体 ＝ `rotation-strategies` 的响应）
- `topic: "plan"`，带 `key` string · `rev` string? · `body` PlanNeeds? —— 某个 pb 工作区的计划（`key` ＝ 工作区根目录；`rev` ＝ 新的输出摘要，断线补发时不携带）
- `topic: "tasks"`，带 `key` string · `body` TasksList? —— 某个会话的任务列表（`key` ＝ sid；消息体 ＝ `tasks-list` 的响应）
- `topic: "needs"`，带 `key` string? —— 需手动处理事项可能已变化（`key` ＝ 该会话的 sid；不携带 ＝ 涉及多个会话 / 会话以外的事项，全量重新查询）
- `topic: "login"`，带 `key` string · `body` SignInState? —— 一个登录作业已自行结束（`key` ＝ 作业编号）
- `topic: "machines"` —— 本端的机器表
- `topic: "machine"`，带 `key` string · `body` MachineState? —— 本端连接的某台远程机器的当前状态（`key` ＝ 该机器的名称）
- `topic: "empty"`，带 `body` FleetLines? —— 本端汇总所有机器后生成的文案：首屏文案 ＋ 机器列表计数文案（消息体 ＝ `machine-read` 响应的 `empty`）
- `topic: "session_hidden"`，带 `key` string · `body` HiddenNow? —— 某个运行中会话的隐藏状态已变化（`key` ＝ sid）
- `topic: "files_dir"`，带 `key` string —— 某个正在浏览的目录中有变化（`key` ＝ 该目录的 `WirePath::key`）
- `topic: "history_list"` —— 会话列表可能已变化
- `topic: "groups"` —— 该机器上的分组数据已变化
- `topic: "session_queue"`，带 `key` string · `body` QueueList? —— 某个会话的输入队列（`key` ＝ sid；消息体 ＝ `session-queue-read` 的响应：完整列表）
- `topic: "attach"`，带 `key` string · `body` AttachDraftShown? —— 桌面端某个草稿的附件栏（`key` ＝ 草稿编号；消息体 ＝ 本机后端生成的附件栏，同 `attach-draft-view` 的响应）
- `topic: "outbox"`，带 `key` string · `body` OutboxShown? —— 桌面端某个会话的待发送队列（`key` ＝ sid；消息体 ＝ 本机后端生成的数据，同 `outbox-view` 的响应，目标机器在消息体中）
- `topic: "screens"` —— 该机器的屏幕列表可能已变化（不带消息体：客户端重新查询 `screen-list`）
- `topic: "translate"`，带 `key` string · `body` TranslateNow? —— 某个会话的译文（`key` ＝ sid；消息体 ＝ `TranslateNow`，`cells` 只包含本次变化的字段）

### `sessions_replayed`

**该机器的运行中会话列表已上报完成**：观测端首次扫描完成、对每个运行中会话发送 `session_added` 之后发送**一次**。

（无字段）

### `session_file_gone`

**运行中会话的记录文件已消失**（被删除 / 被重命名）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `session_id` | string | 会话 id |
| `path` | string | 消失的记录文件 |
| `said` | Words | 显示文案（由后端生成，两端原样显示） |

### `session_file_reread`

**运行中会话的记录文件已被修改，已从头重新读取**（被截短 · 或游标之前的内容被原地改写）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `session_id` | string | 会话 id |
| `path` | string | 被修改、已从头重新读取的记录文件 |
| `why` | RereadWhy | 从头重新读取的原因 |
| `lines` | number | 重新读取后该记录的完整行数 L（之后第一帧 `line` 的 `seq` 即为它） |
| `said` | Words | 显示文案（按 `why` 生成，两端原样显示） |

### `files_batch`

**批量操作（同一台机器上的复制 · 删除 · 修改权限，两台机器之间的复制）的当前进度**。

| 字段 | 类型 | 说明 |
|---|---|---|
| `ticket` | string | 该批量操作的幂等键（发起时传入，后端只作为不透明字符串回填） |
| `done` | number | 已完成的项数 |
| `total` | number | 总项数 |
| `current` | WirePath? | 当前处理的项（相对于根目录的路径）；全部完成后缺失 |
| `bytes_done` | number? | 整组已传输的字节数（只有传输字节的操作上报：两台机器之间的复制）；不上报 ⇒ 缺失 |
| `bytes_total` | number? | 整组的总字节数（同 `bytes_done`，两个字段同时存在或同时缺失） |
| `left_text` | string? | 剩余时间的显示文本（本机后端按该组的平均速度生成，`common::batch_book::left_text`）；无法估计 ⇒ 缺失 |
| `dress` | BatchDress? | 本机后端代窗口执行的批量操作（`files-batch-run`）额外的字段：标题 · 断开说明行 · 同名冲突询问；其他缺失 |

### `probe`

**测试连接的一次进度更新**（仅在 `remote-probe` 运行时出现）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `ticket` | string | 本次测试连接的关联标识（由 `remote-probe` 传入，进度帧原样回填，用于对应到订阅） |
| `cell` | JSON | 一次进度：`said` · `tone` · `segs` · `end`（仅最后一次有） |

### `live_card`

`live_card` 帧的消息体：哪个会话、哪个运行的哪张卡片，该卡片在本连接上的帧序号，以及本帧的操作。

| 字段 | 类型 | 说明 |
|---|---|---|
| `sid` | string | 会话 id |
| `run` | string? | 所属的子 agent 运行；缺失 ＝ 主运行（主标签页只显示主运行） |
| `card` | number | 卡片编号（本进程的段号，在整台机器内唯一） |
| `n` | number | 该卡片在本连接上的帧序号：`open` 从 0 开始，之后连续 |
| `op: "open"` | 带 `rid` string · `phase` LivePhase · `clipped` bool · `blocks` [LiveBlock] | 完整卡片（新建 · 本连接刚开始订阅该会话 · 发件队列曾满 · 正文曾截断头部）：按它整体替换 |
| `op: "block"` | 带 `i` number · `block` BlockKind · `tool` string? | 第 `i` 块开始（种类字段名为 `block`：`kind` 已用作帧的标签） |
| `op: "text"` | 带 `i` number · `keep` number · `tail` [MdBlock] | 第 `i` 块（文本块）追加一段文本：其顶层块的前 `keep` 块不变，从第 `keep` 块起替换为 `tail` （后端只重新解析最后一个顶层块之后的部分，`tail` 通常只有一两块） |
| `op: "awaiting"` | — | 上游输出已结束，等待写入记录 |
| `op: "close"` | 带 `why` LiveWhy | 移除卡片（原因见 `LiveWhy`；客户端对所有原因的处理相同：移除） |

### `session_runs`

会话的运行表（主运行之外的子 agent 运行）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `sid` | string | 会话 id |
| `runs` | [RunInfo] | 表中的子 agent 运行（全量） |
| `ended` | [RunEnded] | 被移出表的已结束子 agent 运行 |
| `groups` | RunGroups? | 列表的三组（各为 `runs` 中的运行 id，最近有活动的在前）：出口按这三组排列，不按 `state` 分组 |
| `summary` | Words? | 该会话 agent 标签的已生成文本（「agent n · m 在跑」·「agent n」）；表为空 ⇒ 不上线 |
| `sentAt` | number? | 目标机器写出该帧的时刻（目标机器时钟，毫秒），同会话视图数据的 `sentAt`：写出时标记（后端 `wire::FrameExit::stamp_at`）；接收端换算为本机时间基准后去掉它（`Frame::received_at`） |

### `session_branch`

会话记录的**主线外列表**（用户回退重发后留在文件中的旧分支）：这些记录的 `id`。

| 字段 | 类型 | 说明 |
|---|---|---|
| `sid` | string | 会话 id |
| `path` | string | 该会话记录在目标机器上的绝对路径 |
| `at` | number | 前若干条不变 |
| `off` | [string] | 从第 `at` 条起的记录 `id`（之后没有更多：列表到此结束） |
| `runs` | [BranchRun] | 段首位于本帧记录中的段（`BranchRun`，`at` 是在完整列表中的下标；`n` 是整段长度，可超出本帧末尾） |
| `sum` | string | 列表前 `at + off.len()` 条的摘要：客户端在 `stream-watch` 的 `branch` 中原样传回，后端据此判断客户端持有的前缀是否仍然有效 |

### `terminal_screen`

**一个终端的当前整屏内容**（终端实时预览；在 `terminal-follow` 之后才出现）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `ticket` | string | 订阅标识（`terminal-follow` 时由客户端提供，后端只作为不透明字符串回填） |
| `seq` | number | 本订阅中的帧序号（从 1 开始连续） |
| `view` | Preview | 屏幕内容（同 `terminal-preview` 的响应） |
| `input` | TermInput | 输入方式（同终端列表中的对应字段）：托管终端写当前持有者，持有者变化时即使画面未变也推送一帧；tmux 终端恒为 `shared` |

### `terminal_follow_end`

**终端订阅已停止**（不会再有画面）；后端已丢弃该订阅标识。

| 字段 | 类型 | 说明 |
|---|---|---|
| `ticket` | string | 订阅标识 |
| `why` | FollowEnd | 停止原因（供程序识别） |
| `said` | string | 显示文案（由后端生成，界面原样显示） |

### `relayed`

**本机后端转发的其他机器常驻流上的事件**（各机器的常驻流由本机后端管理，`control/feeds.rs`；桌面端只读取本机这一条）。

- `what: "line"`，带 `machine` string · `line` string —— 该机器流上的一行，原样转发（不构建树、不修改任何字节）
- `what: "gap"`，带 `machine` string —— 该机器流上有一行超长、整行被丢弃（或本端转发时因拥塞丢弃了一行）
- `what: "ended"`，带 `machine` string —— 该机器的这条连接已断开（下一条连接从其 hello 开始）
- `what: "seats"`，带 `machine` string · `seats` SessionSeats —— 本机后端按该机器的会话列表归并的结果（`control/feeds.rs`）：紧跟在被归并的那一行之后；新连接的流在该机器的 hello 之后收到一份全量
- `what: "live"`，带 `machine` string · `live` LiveNow —— 本机后端按该机器的实时卡片面板归并的一处变化（取代该机器流上原始的 `live_card` 行）

### `session_seats`

**某台机器会话列表中变化条目的当前完整数据**（`Relayed::Seats` · 本机 `Frame::SessionSeats` 的消息体）：桌面端只按它更新本地副本、按它重放，不自行归并。

| 字段 | 类型 | 说明 |
|---|---|---|
| `seats` | [SessionSeat] | 变化的条目（`whole` ⇒ 该列表中的全部条目） |
| `listed` | bool | 该机器已在本连接上报告运行中会话列表上报完成 |
| `whole` | bool? | 全量：按它替换本地副本中该机器的全部数据（不在其中的即已不存在） |

### `live_now`

**某台机器实时卡片面板上的一处变化**（`Relayed::Live` · 本机 `Frame::LiveNow` 的消息体）：变化方式 ＋ 该位置的当前全量数据（订阅丢失过更新时发送全量，桌面端不自行归并）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `change` | LiveChange |  |
| `whole` | LiveCards |  |

### `session_unread`

**本连接上某个会话的未读数**：本连接未订阅该会话期间，目标机器推送的需建卡片的行数，以及已生成的文本（只经 `SessionUnread::counted` 生成）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `sid` | string |  |
| `said` | Words? | 已生成的文本（超过 99 写「99+」）；缺失 ⇒ 没有未读（不显示） |

## 2. 信封与帧中用到的类型

#### `HelloHead`

hello 的头部：版本检查第一步只解码它（完整格式无法解码时，也能识别是否为 cc-monitor 后端及其版本）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `build_id` | string | 该后端二进制的标识（`BUILD_ID`） |

#### `PlanNeeds`

`changed {plan}` 的消息体：该工作区当前的待审阅数（未确认的、不含 agent 向用户提问的事项，同 `plan-read` 的 `needCount`）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `needs` | number |  |

#### `HiddenNow`

`changed {session_hidden}` 的消息体：该会话隐藏字段的当前值（不隐藏 ⇒ `null`）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `hidden` | Hidden? |  |

#### `RunGroups`

运行表分成的三组（`SessionRuns::groups`）：运行中的全部列出 · 最近结束的至多若干个 · 其余（含状态未知的）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `running` | [string] |  |
| `recent` | [string] |  |
| `older` | [string] |  |
| `older_text` | Words? | 「更早」组的组标题文本（「更早 ×n」），两端原样显示；该组为空 ⇒ 不上线 |
| `running_text` | Words? | 监控面板格子上的 agent 标签（「在跑 · agent n」，n 为运行中组的数量），两端原样显示；没有运行中的 ⇒ 不上线 |
| `peek` | [string]? | 监控面板 peek 列显示的运行（按三组顺序：运行中 ++ 最近 ++ 更早，取前若干个，数量由后端决定）；表为空 ⇒ 不上线 |
| `peek_more_text` | Words? | peek 未列出的剩余数量文本（「+n」）；全部已列出 ⇒ 不上线 |

#### `RunLine`

一段已生成的文本。

| 字段 | 类型 | 说明 |
|---|---|---|
| `text` | Words |  |
| `from` | number? |  |

#### `RunExplain`

说明区块（`RunInfo::explain`）：解释当前状态的原因。

| 字段 | 类型 | 说明 |
|---|---|---|
| `lead` | Words? | 开头字段（状态未知时单独写出状态文本）；其他 ⇒ 不上线 |
| `line` | RunLine |  |
| `note` | Words? | 字号较小的补充说明 |
| `refresh` | bool? | 显示［刷新］按钮（状态未知时） |

#### `RunEndLine`

末尾的结束行（`RunInfo::end`）：状态文本（图标由出口按 `state` 绘制）＋ 一句说明。

| 字段 | 类型 | 说明 |
|---|---|---|
| `head` | Words |  |
| `sub` | RunLine |  |

#### `BranchRun`

主线外列表中的**一段**（一次 Esc 回退掉的、文件中连续的若干条）：段内记录 ＝ 列表 `off[at..at + n]`，框标题按 `said` 显示。

| 字段 | 类型 | 说明 |
|---|---|---|
| `at` | number | 段首在完整列表中的位置（从 0 开始） |
| `n` | number | 段内记录数 |
| `said` | Words | 框标题文本（已生成） |

#### `SessionSeat`

某个会话在该列表中的当前完整数据。

| 字段 | 类型 | 说明 |
|---|---|---|
| `sid` | string |  |
| `seat` | Seat? | 缺失 ⇒ 该列表中已不再包含它 |
| `unread` | Words? | 本连接上它的未读数（同 `SessionUnread::said`）；缺失 ⇒ 没有 |

#### `Seat`

运行中（`session_added` 帧，之后的状态更新视图数据 · 标题 · 路径；连同最新的运行表）或已离开（目标机器返回的去向）。

- `at: "live"`，带 `meta` SessionAdded · `runs` SessionRuns?
- `at: "left"`，带 `left` SessionLeft

#### `SessionActivity`

运行中会话当前的活动（与 agent 类型无关的几种状态；由适配层从该 agent 的进程状态转换而来，无法转换 ⇒ 不提供）。

- `working` —— 一轮正在运行
- `needs_you` —— 等待用户处理（批准 · 回答 · 弹窗）
- `idle` —— 空闲，等待下一条输入
- `background_work` —— 当前轮次已停止，但其在后台启动的命令仍在运行（运行结束后通常会继续工作）

#### `SessionFace`

**会话当前的完整视图数据**（会话三种帧 · 列表行 · 需手动处理行 · 计划 · 会话关系都携带它，嵌入 `face` 字段）：状态点 · 短名称 · 悬停文本 · 状态文本 · 排序 · 可执行的操作。

| 字段 | 类型 | 说明 |
|---|---|---|
| `dot` | SessionDot |  |
| `life` | Life | 该会话的生命周期状态（当前活动只存在于「运行中」分支） |
| `settled` | bool | 目标机器不可见时仍然有效（已结束 · 记录已不存在） |
| `name` | Words | 短名称（运行中 · 需手动 · 已结束 …） |
| `tip` | Words | 悬停文本 |
| `line` | Words | 状态文本（静态文本，不含时长）：运行中且记录可读 ⇒ 目标机器按记录生成（正在执行的步骤 · 等待的类型 · 后台状态说明 …）；否则为该状态的固定文本 |
| `clock` | Clock? | 动态计时部分（同一句文本，时长部分保留 `{dur}` ＋ 起点，由出口按当前时刻填入）；没有 ⇒ 不上线，使用 `line` |
| `peek` | Words? | 悬停卡片文本（等待中 ⇒ 等待的步骤 · 运行中 ⇒ 当前步骤 · 空闲 / 后台 ⇒ 最后一条消息）；没有 ⇒ 不上线 |
| `tone` | Tone |  |
| `order` | number | 监控面板 · 组内的排序（小的在前）：等待用户 0 · 工作中 1 · 后台 2 · 空闲 / 未知 3 · Claude 已退出 4 · 已结束 / 记录已不存在 5 |
| `can` | SessionCan |  |
| `account` | string? | 运行时使用账号库中的哪个账号：目标机器后端在发送 `session_added` 时读取会话进程环境判断一次，该会话之后的视图数据（含离开「运行中」后的）都携带它 |
| `needs` | Needs? | 等待中的请求（格式同会话信息的 `needs`）：只经状态文本的生成入口（后端 `saying`）填写，界面据此显示回答区块；携带它 ⇒ 状态点为等待用户（待处理请求 · 需手动处理） |
| `askEnd` | AskEnd? | 上一条请求的结束方式（格式同会话信息的 `askEnd`，`id` 指明是哪一条）：只经后端 `ended` 入口填写（运行中会话的视图数据，与 `needs` 同时到达），界面据此显示回答区块的结束行 |
| `sentAt` | number? | 目标机器写出携带该视图数据的帧的时刻（目标机器时钟，毫秒）：只在写出会话三种帧时标记（后端 `wire::FrameExit::stamp_at`）；接收端（本机后端接收其他机器的 · 手机核心）据此将视图数据中目标机器的时刻换算为本机时间基准并去掉它（`Frame::received_at`），出口不读取它 |
| `machine` | string? | 机器标签：其他机器的会话 ⇒ 该机器的名称（机器表中的键）；本机后端自己构造的视图数据 ⇒ 不上线 |

#### `Clock`

动态计时文本：其中的 `{dur}` 填入 当前时刻 − `from`（epoch ms），由出口的统一读取入口填写。

| 字段 | 类型 | 说明 |
|---|---|---|
| `text` | Words |  |
| `from` | number |  |

#### `Life`

**会话的生命周期状态**（线上只在此处表示是否运行中）：`{is: "live", activity?}`（能判断当前活动时才携带）· `{is: "reconnectable"}` 程序已退出、tmux 会话仍在 · `{is: "ended", by?}` 进程已不存在（被取代 ⇒ `by` 为取代它的会话）· `{is: "gone"}` 已结束、记录也已不存在 · `{is: "unclear"}` 未知（无法判断 · 目标机器不可见）。

- `is: "live"`，带 `activity` SessionActivity?
- `is: "reconnectable"`
- `is: "ended"`，带 `by` string?
- `is: "gone"`
- `is: "unclear"`

#### `SessionDot`

会话状态点（线上名称与界面状态点使用同一套）。

- `running`
- `asks` —— 待处理请求：等待用户处理、挂起的请求可在界面中回答（会话信息 `needs.ask` 存在）
- `needs-you` —— 需手动处理：等待用户处理、界面无法回答（`needs.ask` 为空，说明在 `manualText`）；状态文本尚未计算出时也使用它
- `background`
- `idle`
- `exited`
- `ended`
- `gone`
- `unknown`

#### `SessionCan`

该会话当前可执行的操作（界面按 `can` 决定是否禁用、按 `why` 显示原因，不自行判断）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `close` | CanClose | 关闭其标签页 |
| `resume` | Allow | 恢复（启动一个新进程继续该记录） |
| `front` | Allow | 前置：将其所在的外部终端窗口切换到前台（标签页行末 ↗ · 右键菜单 · 会话头部 · 快捷键） |
| `attach` | Allow | 在终端里打开：另开一个终端窗口附加到其所在的终端（tmux 会话 · 托管终端） |
| `view` | CanView | 查看其终端：在查看端打开其终端页（桌面底部抽屉 · 手机终端屏幕），见 `CanView` |
| `reattach` | Allow | 程序已退出、tmux 会话仍在 ⇒ 附加到会话 |
| `model` | Allow | 换模型（`session-model`） |
| `permission` | Allow | 切换权限模式（`session-permission`） |
| `stop` | Allow | 停止当前轮次（向该会话发送 Esc）：只在一轮正在运行时可用 |
| `say` | CanSay | 发送消息（消息流下方的输入框，`session-queue-put`）：在终端宿主中运行 · 目标机器不可见（进入待发送队列）· 已结束但可恢复（先恢复再发送）⇒ 可以， `hint` 为输入框的占位文本；不在任何宿主中（非 cc-monitor 启动的）· 程序已退出 · 记录已不存在 · 未知 ⇒ 不可以，`why` 已生成 |
| `end` | Allow | 结束会话（右键菜单 · 多选 · 终端列表 · 占位页使用同一个确认对话框，提交 `sessions-stop`）：运行中且在终端宿主中（无法判断所在位置 ⇒ 提交后由目标机器确认）·程序已退出但 tmux 会话仍在 ⇒ 可以；不在任何宿主中 · 已结束 · 记录已不存在 · 未知 · 不可见 ⇒ 不可以，`why` 已生成 |

#### `Allow`

某项操作当前是否可执行：`{can: "yes"}` · `{can: "no", why: 已生成的原因文本}`。

- `can: "yes"`
- `can: "no"`，带 `why` Words

#### `CanSay`

能否发送消息：`{can: "yes", hint: 输入框的占位文本}` · `{can: "no", why: 已生成的原因文本}`。

- `can: "yes"`，带 `hint` Words
- `can: "no"`，带 `why` Words

#### `CanClose`

能否关闭：`quiet` × · 中键 · W · 批量操作都可关闭 · `menu` 只能在右键菜单中关闭（目标机器不可见时界面自行使用的取值）· `no`。

- `can: "quiet"`
- `can: "menu"`
- `can: "no"`，带 `why` Words

#### `CanView`

能否查看其终端：`{can: "yes", said: 悬停文本, open: 打开的目标}` · `{can: "no", why: 已生成的原因文本}`（禁用状态，悬停 / 长按时显示）。

- `can: "yes"`，带 `said` Words · `open` TermOpen
- `can: "no"`，带 `why` Words

#### `TermOpen`

在本端打开哪个终端：`attach` 附加到其所在的终端（`terminal` ＝ `terminals-list` 中对应行的句柄；容器不带句柄 ⇒ 缺失）· `resume` 其终端已不存在：先恢复再打开。

- `kind: "attach"`，带 `terminal` string?
- `kind: "resume"`

#### `NameFace`

**会话名称的两个字段**（`session_added` · `session_status` 都携带它，平铺在帧上；一轮结束时的通知标题也读取它）： `label` ＝ 名称（与历史列表 · 全文搜索使用同一函数计算）；`title` ＝ 已生成的整行标题（项目 · 分叉 · 后台等标记 · 名称），界面原样显示。

| 字段 | 类型 | 说明 |
|---|---|---|
| `label` | Words |  |
| `title` | Words |  |

#### `TerminalHost`

终端所在的宿主类型（线上 `host`）。

- `tmux`
- `managed` —— 由 cc-monitor 自己持有伪终端的终端（后端 `host/managed.rs` 上报的行）

#### `SessionContainer`

`session_added` 的 `container`：**该运行中会话所在的容器**，取值与 `terminals-list` 相同。

- `host: "tmux"`，带 `terminal` string? —— 在 tmux 终端中（`TMUX_PANE` 格式已校验、tmux 能识别该 pane）
- `host: "managed"`，带 `terminal` string? —— 在托管终端中（进程环境中的 `CCM_HOST` 能识别该托管终端，`terminal` 是其句柄）
- `host: "none"` —— 环境可读取、不在任何宿主中

#### `Unavailable`

`hello.unavailable` 的一项 —— **该命令可以接收，但在该机器上无法执行，以及原因** （用户的决定：无法执行的操作事先协商）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `command` | string | 命令名 —— 取值空间与 `Hello.commands` **相同**（`inbound::command_names`） |
| `code` | string | 无法执行的原因 —— **即实际调用时会返回的命令级 code**（如 `no_tmux`） |
| `said` | string | 禁用时的说明文本（包含机器名、不显示错误码），由本机后端生成（见上「禁用说明由谁生成」） |

#### `Topic`

推送主题（线上 `changed.topic`）。

- `accounts` —— 该机器的账号列表（账号 manifest 被改写）
- `profiles` —— 该机器的配置文件（`~/.cc-monitor/profiles.toml`）
- `quota` —— 该机器额度记录中可显示的字段
- `rotation` —— 该机器上某个会话的轮换（`key` ＝ sid）：会话本身 · 其使用的策略 · 相关信息发生变化
- `rotation_strategies` —— 该机器的策略目录 · 本机使用的策略 · 哪些会话在账号池中
- `plan` —— 该机器上某个 pb 工作区的计划（`key` ＝ 工作区根目录，`rev` ＝ 新的输出摘要，与本地副本相同 ⇒ 无需查询； `body` ＝ `{needs}`：该工作区当前的待审阅数，未确认的、不含 agent 向用户提问的事项，同 `plan-read` 的 `needCount`）
- `tasks` —— 该机器上某个会话的任务列表（`key` ＝ sid）
- `needs` —— 该机器的需手动处理事项可能已变化（`key` ＝ sid：该会话的请求被挂起 · 撤回 · 回答 · 「无人回答时自动回答」设置变化 · 进入或离开等待状态 · 离开「运行中」，重新查询 `sessions-needs` 与该会话的 `history-facts`；不带 `key` ＝ 会话以外的事项（账号需要登录 · MCP 需要登录 · 登录作业已结束）或计划的待审阅数变化，重新查询 `sessions-needs`）
- `login` —— 一个登录作业已自行结束（`key` ＝ 作业编号；`body` ＝ `{state: done \| failed, said?, detail?}`）
- `machines` —— 本端的机器表（`machines.json` 被改写；重新查询 `machines-read`）
- `machine` —— 本端连接的某台远程机器的当前状态（`key` ＝ 该机器的名称；`body` ＝ 该机器的视图数据 `MachineState`；丢失时重新查询 `machine-read`）
- `empty` —— 本端汇总所有机器后生成的文案（首屏文案 ＋ 机器列表计数文案；`body` ＝ `FleetLines`，由各机器的视图数据与上报完成状态汇总生成；丢失时重新查询 `machine-read`）
- `session_hidden` —— 该机器上某个运行中会话的隐藏状态已变化（`key` ＝ sid；`body` ＝ `{hidden}`：隐藏字段，不隐藏 ⇒ `null`）：由注解 · 该机器偏好 · 会话关系变化后判定
- `files_dir` —— 该机器上某个正在浏览的目录中有变化（`key` ＝ 该目录的 `WirePath::key`；目录列表由 `files-browse` 提交）：正在显示该目录的页面带着本地版本标记重新查询 `files-ls`，只获取变化的行
- `history_list` —— 该机器的会话列表可能已变化（会话增减 · 名称 / 状态变化 · 记录增长 · 注解 · 隐藏规则；同一会话在该机器返回下一份列表之前只通知一次）：正在显示列表的页面带着本地版本标记重新查询 `history-list`（远程机器由本机后端带 `fresh` 同步），只获取变化的行
- `groups` —— 该机器上的分组数据已变化（含该机器会话的分组被重命名 · 解散，或该机器会话加入 / 离开分组 · 固定状态变化）：正在显示分组的页面重新查询本机后端 `groups-read`
- `session_queue` —— 该机器上某个会话的输入队列已变化（`key` ＝ sid；`body` ＝ 完整列表，同 `session-queue-read` 的响应）：加入 · 撤回 · 发送 · 标记未送达，由任一端加入的都计入
- `attach` —— 桌面端某个草稿的附件栏已变化（`key` ＝ 草稿编号；`body` ＝ 本机后端生成的附件栏，同 `attach-draft-view` 的响应）：界面只按这一份显示 chip；超过上限不带消息体 ⇒ 重新查询 `attach-draft-view`
- `outbox` —— 桌面端某个会话的待发送队列已变化（`key` ＝ sid；`body` ＝ 本机后端生成的数据，同 `outbox-view` 的响应，目标机器在消息体中）：加入 · 移除 · 开始发送 · 送达 · 撤回 · 目标机器断开或连接；界面只按这一份显示待发送队列；超过上限不带消息体 ⇒ 重新查询 `outbox-view`
- `screens` —— 该机器的屏幕列表可能已变化（屏幕数据目录增减 · 元数据写入 · 输入控制获取或释放；watcher 监视数据目录的 `screens/`，一批变化合并为一帧）：不带消息体，正在显示屏幕的页面重新查询 `screen-list`
- `translate` —— 该机器上某个会话的译文已变化（`key` ＝ sid；`body` ＝ `TranslateNow`：是否开启翻译 · 目标语言 · 本次变化的字段）：一次翻译返回（成功或失败）· `translate-set` · 切换目标语言时各推送一帧；可以丢失，丢失 · 超过上限不带消息体 ⇒ 带上当前显示的段落重新查询 `translate-want`

#### `RereadWhy`

`Frame::SessionFileReread` 的「从头重新读取的原因」。

- `truncated` —— 文件变短（比读取过的最大长度还短）
- `rewritten` —— 未变短，但游标之前的内容被原地改写（末尾指纹不一致）

#### `FollowEnd`

终端订阅停止的原因（`Frame::TerminalFollowEnd` 的 `why`）。

- `gone` —— 该终端已不存在（窗格 / tmux 会话已关闭）
- `lost` —— 监视它的通道已断开（tmux 控制模式客户端已退出、截屏失败），终端可能仍存在
- `too_big` —— 屏幕内容超过单帧上限

#### `RunEnded`

被移出运行表的一个已结束子 agent 运行（`Frame::SessionRuns` 的 `ended` 一项）：标识 · 启动它的工具调用 · 最终状态。

| 字段 | 类型 | 说明 |
|---|---|---|
| `run` | string |  |
| `tool` | string |  |
| `state` | RunState |  |
| `status_text` | Words? | 最终状态的已生成文本（同 `RunInfo::status_text`） |

#### `RunInfo`

子 agent 运行的当前状态（`Frame::SessionRuns` 的一项）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `run` | string |  |
| `label` | string? |  |
| `kind` | string? |  |
| `tool` | string? | 启动它的工具调用（父侧 id）；尚未关联 ⇒ 不上线 |
| `parent` | string? | 启动它的子 agent 运行；由主运行启动（或尚未关联到启动它的调用）⇒ 不上线 |
| `state` | RunState |  |
| `status_text` | Words? | 状态的已生成文本（运行中 · 完成 · 失败 · 已中止 · 状态未知）：出口原样显示，不按 `state` 选择文案 |
| `took_text` | Words? | 结束后的耗时文本（「用时 6m」：`ended_ms` − `started_ms`，两端时刻都已确定）；运行中 · 状态未知 · 缺少任一端 ⇒ 不上线 |
| `label_text` | Words? | 名称的已生成文本：`label`，没有 ⇒ 通用名称（「agent」） |
| `last` | RunDid? |  |
| `last_text` | Words? | `last` 的已生成文本（写回复中 · 思考中 · 调用 X）；没有 `last` ⇒ 不上线 |
| `waiting` | string? | 正在等待结果的工具（其最近一条记录是尚未获得结果的工具调用，且仍在运行） |
| `started_ms` | number? | 开始：启动它的那条记录（未找到 ⇒ 其自身最早的一条） |
| `started_text` | string? | 「开始时间」文本（`started_ms` 按查看端时区显示的时刻，推送时按该流的时区生成，`Frame::stamp`；界面原样显示、不换算）：信息行的第一部分 |
| `active_ms` | number? | 最近活动：其自身最近一条记录 |
| `why` | RunWhy? | 产生该结果的原因（运行中 ⇒ 不上线） |
| `error` | string? | 以失败结束时的原始错误信息（可获取时才有；至多 `observe::runs::ERROR_CHARS` 个字符） |
| `background` | bool? | 启动方未等待它、继续执行自己的任务（后台启动；否则不上线） |
| `facts` | [RunLine]? | 信息行的各部分（已运行 · 用时 · 最近 · 工具 ×n · agent ×n · 后台启动；「开始时间」在 `started_text`）；一部分都没有 ⇒ 不上线 |
| `explain` | RunExplain? | 说明（运行中且未在等待 ⇒ 不上线） |
| `end` | RunEndLine? | 结束行（运行中 ⇒ 不上线） |
| `needs` | Needs? | 其挂起的待处理请求（格式同会话信息的 `needs`，取最早挂起的一条）；没有 ⇒ 不上线 |
| `kids` | [string]? | 由它直接启动、仍在表中的子 agent 运行（按开始顺序）：agent 页据此将它们挂在其下；没有启动过 ⇒ 不上线 |
| `kids_text` | Words? | 折叠时显示的文本（「下面 n 个 · m 个在跑」，统计其下整棵子树）；没有启动过 ⇒ 不上线 |
| `kids_open` | bool? | 页面打开时其子项是否展开：第一层展开，第二层起折叠；下层有活动也不改变 |

#### `RunState`

子 agent 运行的五种状态。

- `running`
- `done`
- `failed`
- `stopped` —— 被中止
- `unknown` —— 没有任何结束信号、子记录长时间未更新（`observe::runs::STALE_AFTER`）：不视为运行中

#### `RunWhy`

子 agent 运行产生该结果的原因（`RunInfo::why`）。

- `reported` —— 由启动方报告（已获得结果 / 已收到结束通知）
- `own` —— 其自身的记录写出了最终结果
- `quiet` —— 没有结束信号、其记录长时间未更新（状态未知）
- `orphaned` —— 启动它的会话已退出，无法再收到结束信号（状态未知）

#### `RunDid`

运行最近的活动（通用取值；某种 agent 的哪类记录对应哪种活动由该 agent 的适配层判断）。

- `t: "say"` —— 正在写回复
- `t: "think"` —— 正在思考
- `t: "tool"`，带 `name` string —— 调用了一个工具

#### `LiveBlock`

实时卡片中的一个块。

| 字段 | 类型 | 说明 |
|---|---|---|
| `kind` | BlockKind |  |
| `md` | [MdBlock]? | 文本块已到达正文解析出的顶层块（只有文本块有；思考不展开、工具参数不显示） |
| `tool` | string? | 工具块的工具名 |

#### `LiveOp`

实时卡片单帧的操作（`op` 是标签）。

- `op: "open"`，带 `rid` string · `phase` LivePhase · `clipped` bool · `blocks` [LiveBlock] —— 完整卡片（新建 · 本连接刚开始订阅该会话 · 发件队列曾满 · 正文曾截断头部）：按它整体替换
- `op: "block"`，带 `i` number · `block` BlockKind · `tool` string? —— 第 `i` 块开始（种类字段名为 `block`：`kind` 已用作帧的标签）
- `op: "text"`，带 `i` number · `keep` number · `tail` [MdBlock] —— 第 `i` 块（文本块）追加一段文本：其顶层块的前 `keep` 块不变，从第 `keep` 块起替换为 `tail` （后端只重新解析最后一个顶层块之后的部分，`tail` 通常只有一两块）
- `op: "awaiting"` —— 上游输出已结束，等待写入记录
- `op: "close"`，带 `why` LiveWhy —— 移除卡片（原因见 `LiveWhy`；客户端对所有原因的处理相同：移除）

#### `LivePhase`

实时卡片当前所处的阶段。

- `streaming` —— 上游仍在输出
- `awaiting` —— 上游输出已结束，该轮记录尚未到达

#### `LiveWhy`

移除卡片的原因。

- `record` —— 该轮记录已到达（整轮覆盖）
- `broken` —— 上游中途断开（Esc 中断 · 上游断开 · 流转发时缺少序号）
- `error` —— 上游以错误结束
- `evicted` —— 达到上限被淘汰（同一运行 2 张 · 整台机器 16 张）
- `gone` —— 会话已移除 / 子 agent 运行已结束
- `unwatched` —— 已不在本连接的订阅列表中

#### `BranchHeld`

`stream-watch.branch` 的一项：这条连接需要该会话的主线外列表；本地已有该记录（`path`）的前 `at` 条、摘要 `sum`（来自上一帧 `session_branch`）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `sid` | string |  |
| `path` | string? |  |
| `at` | number? | 本地副本的前几条（取本地最后一帧 `session_branch` 的 `at + off.len()`；本地没有时为 `0`） |
| `sum` | string? |  |

#### `WatchAsk`

`stream-watch` 的请求参数：订阅哪些会话（全量替换）＋ 需要哪些会话的主线外列表、本地各已有什么（`branch`；不提供 ＝ 一份都不要）＋ 本地仍保留、需要该机器说明去向的会话（`kept`）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `sids` | [string] | 订阅的会话 id（为空 ＝ 不订阅任何会话） |
| `branch` | [BranchHeld]? | 需要哪些会话的主线外列表、本地各已有什么（可缺省 ＝ 一份都不要） |
| `kept` | [string]? | 本地仍保留记录、需要该机器说明其去向的会话 id：该机器报完列表后仍未提及的，这条连接收到一帧「已结束」（可缺省 ＝ 一个都没有） |

#### `WatchFrom`

`stream-watch` 响应中的一项：该会话刚加入这条流的订阅列表，它的记录从第 `seq` 行起推送（`seq` 与行帧使用同一个行号空间）；`[0, seq)` 一段由客户端按骨架补齐（`history-index` 从上次的末尾续读）。

| 字段 | 类型 | 说明 |
|---|---|---|
| `sid` | string | 会话 id |
| `path` | string | 该会话记录在所在机器上的绝对路径 |
| `seq` | number | 这条流从这一行起推送它 |

#### `WatchReply`

`stream-watch` 的响应。

| 字段 | 类型 | 说明 |
|---|---|---|
| `from` | [WatchFrom] | 刚加入订阅列表的会话，每份记录一项（已在列表中的不返回） |

#### `Request`

**入方向**请求信封。

| 字段 | 类型 | 说明 |
|---|---|---|
| `id` | string | 客户端发号的不透明串，应答原样回显；同一时刻在跑的命令里不许重复 |
| `cmd` | string | 命令名（`hello.commands` 里的一个） |
| `args` | JSON? | 命令的参数对象；缺 ＝ `null` |
| `within_ms` | number? | 发起方这一发愿意等多久（毫秒） |
| `view` | JSON? | 出口的声明（要哪几格 · 哪几格不要）；缺 ＝ `null` ＝ 全量 |
| `tz` | string? | 看的那一台的时区（IANA 名）：回包里「几点」「今天 / 昨天」按它写 |
| `called` | string? | 看的那一端怎么称呼本台（连本台的客户端登记的名字：远端是机器表里那台的名字，本机是「本机」那个词）：「<目录> · <机器>」这类句子照它写 |
| `machine` | string? | 这一问问的是哪台（机器表里那台的名字）：带了 ⇒ 经那台的常驻流转过去，本后端不自己答 |

## 3. 协议级错误码

与具体命令无关；命令自身的错误码列在各命令下。

| 错误码 | 触发条件 |
|---|---|
| `bad_request` | 该行不是合法的请求信封 JSON（无法得知 `id` 时返回空字符串） |
| `line_too_long` | 单行超过 1 MiB，整行丢弃 |
| `unknown_command` | `cmd` 不在本后端的命令表中 |
| `duplicate_id` | 相同 `id` 的命令仍在运行 |
| `handler_panicked` | 处理器内部发生 panic（进程继续运行） |
| `not_cancellable` | `cancel` 指向一条阻塞类命令：该命令开始执行后无法取消，需等待它自身的响应 |
| `shutting_down` | 后端正在关闭，新到达的阻塞类命令不会执行 |
| `local_only` | 该命令只写本端独有的文件，经中继从其他机器转发来的连接上不会执行 |
| `feature_off` | 该命令已编译进后端，但本机关闭了登记它的插件（插件开关）；错误信息中给出插件名 |

## 4. 入方向命令

请求信封的字段见第 2 节 `Request`；响应是一帧 `reply`：成功时为 `ok: true` ＋ `data`（无返回值时省略），失败时为 `ok: false` ＋ `code` · `said` · `detail`（个别错误码另带 `data`）。
每条命令的字段、错误码与写入语义见其所属功能的参考文件（ccm 参考文件），下表每个功能一行。

| 功能 | 命令 | 参考 |
|---|---|---|
| sessions | 93 条 | [src/shared/ccm/sessions.md](../shared/ccm/sessions.md) |
| accounts | 39 条 | [src/shared/ccm/accounts.md](../shared/ccm/accounts.md) |
| files | 40 条 | [src/shared/ccm/files.md](../shared/ccm/files.md) |
| machines | 44 条 | [src/shared/ccm/machines.md](../shared/ccm/machines.md) |
| bus | 7 条 | [src/shared/ccm/bus.md](../shared/ccm/bus.md) |
| screens | 16 条 | [src/shared/ccm/screens.md](../shared/ccm/screens.md) |
| plan | 12 条 | [src/shared/ccm/plan.md](../shared/ccm/plan.md) |
| assets | 20 条 | [src/shared/ccm/assets.md](../shared/ccm/assets.md) |
| translate | 4 条 | [src/shared/ccm/translate.md](../shared/ccm/translate.md) |

## 5. CLI 子命令

一次性调用：`ccm -- --子命令 …`（开头的 `--` 之后的参数由后端解析）；接受 `args` 的命令从 stdin 读取 JSON，或通过 `--args-b64 <base64>` 经 argv 传入（二选一，上限与错误码见 `IPC-PROTOCOL.md` §8），向 stdout 输出一行 JSON。
标注「＝ 帧命令」的子命令与流上同名命令使用同一个处理器。本表随二进制分发的版本：`ccm -- --commands`（同一入口，`stream/catalog.rs`）。

| 子命令 | 说明 |
|---|---|
| `--accounts-add` | ＝ 帧命令 `accounts-add`：新建一个账号 |
| `--accounts-init` | ＝ 帧命令 `accounts-init`：新建账号库 |
| `--accounts-login-cmd` | ＝ 帧命令 `accounts-login-cmd`：在终端中登录一个账号的命令行 |
| `--accounts-mcp-pick` | ＝ 帧命令 `accounts-mcp-pick`：两边都修改过的条目使用哪个版本 |
| `--accounts-mcp-read` | ＝ 帧命令 `accounts-mcp-read`：本机各账号共用的用户级 MCP 当前状态 |
| `--accounts-mcp-remove` | ＝ 帧命令 `accounts-mcp-remove`：从各账号共用的用户级 MCP 中删除一项 |
| `--accounts-mcp-sync` | ＝ 帧命令 `accounts-mcp-sync`：停止 / 开启各账号之间的用户级 MCP 同步（定义与登录共用一个开关） |
| `--accounts-remove` | ＝ 帧命令 `accounts-remove`：删除一个账号 |
| `--accounts-repair` | ＝ 帧命令 `accounts-repair`：修复账号库（幂等） |
| `--accounts-rollback` | ＝ 帧命令 `accounts-rollback`：按一份备份还原 |
| `--accounts-set-default` | ＝ 帧命令 `accounts-set-default`：设置默认账号 |
| `--accounts-verify` | ＝ 帧命令 `accounts-verify`：校验账号库 |
| `--agent-home-check` | ＝ 帧命令 `agent-home-check`：那个目录能不能当 agent 家目录 |
| `--aliases-block-install` | ＝ 帧命令 `aliases-block-install`：别名块装进人选的那份启动文件 |
| `--aliases-block-remove` | ＝ 帧命令 `aliases-block-remove`：别名块卸掉 |
| `--aliases-block-render` | ＝ 帧命令 `aliases-block-render`：别名块预览 |
| `--aliases-read` | ＝ 帧命令 `aliases-read`：启动文件候选（用于接入设置） |
| `--android-shot` | ＝ 帧命令 `android-shot`：安卓屏：设备截图，回路径与宽高 |
| `--android-tap` | ＝ 帧命令 `android-tap`：安卓屏：在设备像素点一下（有人接手时不送） |
| `--android-tree` | ＝ 帧命令 `android-tree`：安卓屏：读控件树 |
| `--android-type` | ＝ 帧命令 `android-type`：安卓屏：打一段可打印 ASCII（有人接手时不送） |
| `--answer-hook` `<agent>` | 会话级 hook 的客户端（待处理请求（批准 · 提问 · 计划审批）与轮次相关的事件都经由它；agent 的 hook 设置中直接调用它，不经 shell）：读取 hook 的 stdin，经本机后台服务的 `needs-ask` 提交；需要人工回答的挂起等待，拿到答案后向 stdout 输出该 agent 要求的完整响应；轮次事件（提交消息 · 轮次结束 · 空闲通知）交给后台服务记录，不输出任何内容；后台服务不在 · 连接断开 · 终端侧已先回答时，不输出任何内容。退出码恒为 0 |
| `--apikey-key-set` | ＝ 帧命令 `apikey-key-set`：为一个账号写入 key，写入后读回 |
| `--assets-catalog` | ＝ 帧命令 `assets-catalog`：本机立即扫描一次并记录，返回完整资产目录 ＋「本机缺少什么」 |
| `--assets-catalog-merge` | ＝ 帧命令 `assets-catalog-merge`：把另一台后端的整份目录并进来 |
| `--assets-sync` | ＝ 帧命令 `assets-sync`：本机常驻后端沿池里那条 SSH 同步资产目录 |
| `--attach-draft-drop` | ＝ 帧命令 `attach-draft-drop`：✕ 移除草稿附件列表中的一个文件（正在传输时取消传输；已上传完成时在目标机器上删除该编号）；返回当前附件列表 |
| `--attach-draft-put` | ＝ 帧命令 `attach-draft-put`：向一条草稿的附件列表添加若干文件（桌面端放进本机暂存区的文件 ＋ 名称 · 字节）：列表不存在时按会话所在机器新建；返回当前附件列表 |
| `--attach-draft-retry` | ＝ 帧命令 `attach-draft-retry`：［重试］草稿附件列表：失败的 · 本机副本无法打开的重新排队，已断开的再试一次；返回当前附件列表 |
| `--attach-draft-take` | ＝ 帧命令 `attach-draft-take`：发送：全部上传完成时返回编号（按顺序）并清空附件列表；仍有未上传完成的返回 `null` |
| `--attach-draft-view` | ＝ 帧命令 `attach-draft-view`：草稿附件列表的当前状态（推送帧丢失 · 未带消息体时重新请求） |
| `--authorized-keys-add` | ＝ 帧命令 `authorized-keys-add`：把一行公钥合并进本机的 `authorized_keys` |
| `--backend-log` | ＝ 帧命令 `backend-log`：本机后端 stderr 诊断文件的末尾部分 |
| `--bookmarks-edit` | ＝ 帧命令 `bookmarks-edit`：切换 · 删 · 加几条书签，回改完的整份 |
| `--bookmarks-read` | ＝ 帧命令 `bookmarks-read`：本机的书签 |
| `--bus-commit` | ＝ 帧命令 `bus-commit`：推已读位置（比令牌） |
| `--bus-inbox` | ＝ 帧命令 `bus-inbox`：只读看一个 agent 收件箱的尾巴 |
| `--bus-list` | ＝ 帧命令 `bus-list`：谁在线 + 各自待读多少 |
| `--bus-peek` | ＝ 帧命令 `bus-peek`：读新信（不推已读位置） |
| `--bus-send` | ＝ 帧命令 `bus-send`：发一封信：核信封、照规矩收进收件箱 |
| `--bus-unread` | ＝ 帧命令 `bus-unread`：未读几封 |
| `--ccm-skill-install` | ＝ 帧命令 `ccm-skill-install`：把本机二进制自带的整套 ccm skill 安装到本机 |
| `--ccm-skill-state` | ＝ 帧命令 `ccm-skill-state`：安装整套 ccm skill 到本机前的预览 |
| `--ccm-user-path` | ＝ 帧命令 `ccm-user-path`：`ccm` 所在目录是否在用户级 `PATH` 中 · 添加 · 移除 |
| `--chores-mark` | ＝ 帧命令 `chores-mark`：记下「待办」里的一个选择 |
| `--chores-merge` | ＝ 帧命令 `chores-merge`：向各机器查询「文件与数据」，合并文件计数 |
| `--commands` `[--feature <功能>] [--reads] [--agent]` | 列出全部命令及其用途：向 stdout 输出一行 `{commands: [{cmd?, cli?, usage?, what, args?, tier?, feature?}]}`（`cmd` 帧命令名 · `cli` 子命令 · `what` 一句话说明 · `args` 是否接受参数 · `tier` 写入语义：`read` 只读 · `target` 幂等 · `cas` 条件写入 · `keyed` 带幂等键 · `action` 动作 · `feature` 所属功能；仅在流上可用的命令没有 `cli`，CLI 独有的命令没有 `cmd` 与 `tier`）；筛选条件可叠加：`--feature` 只列出该功能的命令 · `--reads` 只列出 `tier` 为 `read` 的命令 · `--agent` 只列出 agent 可用的命令 |
| `--compose-hint` | ＝ 帧命令 `compose-hint`：输入框打 `/` 那张补全列表（命令表按台 · 会话缓存，列表刚打开才重拉） |
| `--data-report` | ＝ 帧命令 `data-report`：「文件与数据」的视图数据 |
| `--diagnostics-report` | ＝ 帧命令 `diagnostics-report`：日志页的诊断信息整段 |
| `--drift-report` | ＝ 帧命令 `drift-report`：本机后端的偏差记录 |
| `--exit-policy-read` | ＝ 帧命令 `exit-policy-read`：读取「退出行为」的值（该值保存在后端所在的机器上） |
| `--exit-policy-set` | ＝ 帧命令 `exit-policy-set`：写「退出行为」那个值，写完读回 |
| `--ext-list-here` | ＝ 帧命令 `ext-list-here`：设置「扩展」页表格中本机的部分（不查询可达表） |
| `--ext-note-set` | ＝ 帧命令 `ext-note-set`：写 / 改 / 清一个扩展的备注 |
| `--ext-uninstall-apply` | ＝ 帧命令 `ext-uninstall-apply`：从本机卸载一个扩展 |
| `--ext-uninstall-preview` | ＝ 帧命令 `ext-uninstall-preview`：从本机卸载一个扩展前的预览卡片 |
| `--features-matrix` | ＝ 帧命令 `features-matrix`：各机器 × 各插件：开启 · 关闭 · 缺少什么 · 被谁依赖 |
| `--features-set` | ＝ 帧命令 `features-set`：修改本机关闭的插件（内核插件 · 正被依赖的插件拒绝关闭），重启后生效 |
| `--files-archive-session` | ＝ 帧命令 `files-archive-session`：归档一条会话 |
| `--files-batch-answer` | ＝ 帧命令 `files-batch-answer`：回答本机后端代为执行的批量操作中的同名冲突询问 |
| `--files-batch-run` | ＝ 帧命令 `files-batch-run`：本机后端代窗口跑一组（复制 · 删除 · 改权限 · 两台之间搬） |
| `--files-batch-stop` | ＝ 帧命令 `files-batch-stop`：取消一组复制 · 删除 · 修改权限操作 |
| `--files-case` | ＝ 帧命令 `files-case`：这个目录所在的盘比名字折不折大小写 |
| `--files-chmod` | ＝ 帧命令 `files-chmod`：一组改成同一个 unix 权限位 |
| `--files-commit-text` | ＝ 帧命令 `files-commit-text`：按块读回、拼起来、覆盖写 |
| `--files-commit-upload` | ＝ 帧命令 `files-commit-upload`：把暂存区里一份传完的上传件挪进目标 |
| `--files-copy` | ＝ 帧命令 `files-copy`：同根内复制一组 |
| `--files-create` | ＝ 帧命令 `files-create`：在文件管理目标根底下新建一份此前不存在的文件 |
| `--files-delete` | ＝ 帧命令 `files-delete`：删一组（文件 · 空目录 · 显式递归的整棵） |
| `--files-delete-session` | ＝ 帧命令 `files-delete-session`：删一份历史会话 |
| `--files-extract` | ＝ 帧命令 `files-extract`：解压到一个新目录 |
| `--files-find` | ＝ 帧命令 `files-find`：在常驻索引里查 |
| `--files-grep` | ＝ 帧命令 `files-grep`：在一个目录底下按内容搜 |
| `--files-home` | ＝ 帧命令 `files-home`：后端这个用户的 home |
| `--files-index-rebuild` | ＝ 帧命令 `files-index-rebuild`：重建常驻文件名索引：走一遍，做完返回 |
| `--files-index-status` | ＝ 帧命令 `files-index-status`：索引的新鲜度 / 条目数 / 常驻字节 |
| `--files-ls` | ＝ 帧命令 `files-ls`：列一个目录的直接子项 |
| `--files-menu` | ＝ 帧命令 `files-menu`：选中这些项时桌面端菜单的视图数据 |
| `--files-mkdir` | ＝ 帧命令 `files-mkdir`：新建一个目录 |
| `--files-pull` | ＝ 帧命令 `files-pull`：把目标机器上的一个文件拉取到本机后端（有大小上限） |
| `--files-pull-part` | ＝ 帧命令 `files-pull-part`：读取已拉取完成的文件中的一段（消息体） |
| `--files-read-chunk` | ＝ 帧命令 `files-read-chunk`：按字节寻址分块读回 |
| `--files-read-text` | ＝ 帧命令 `files-read-text`：读一份文本进编辑器 |
| `--files-rename` | ＝ 帧命令 `files-rename`：重命名 / 在同一根目录内移动 |
| `--files-size` | ＝ 帧命令 `files-size`：算一个目录有多大 |
| `--files-stage-chunk` | ＝ 帧命令 `files-stage-chunk`：存盘的一块进暂存区 |
| `--files-stat` | ＝ 帧命令 `files-stat`：一个路径的元数据 |
| `--files-text-part` | ＝ 帧命令 `files-text-part`：收一段要存的全文（体） |
| `--files-text-save` | ＝ 帧命令 `files-text-save`：全部内容已传完，保存到目标机器上的文件 |
| `--files-unarchive-session` | ＝ 帧命令 `files-unarchive-session`：取消归档一条会话 |
| `--files-write-text` | ＝ 帧命令 `files-write-text`：覆盖写一份已经在的普通文件 |
| `--first-run` | ＝ 帧命令 `first-run`：首次运行「开始用」三步各自打没打勾 |
| `--groups-here` | ＝ 帧命令 `groups-here`：本机的分组与侧栏部分：本机有成员的各分片 ＋ 带分组 · 固定 · 在侧栏上的会话 |
| `--groups-here-write` | ＝ 帧命令 `groups-here-write`：重命名 · 解散 · 嵌套 · 摆放 · 关闭，只写本机的分片（由本机后端分发） |
| `--history-annotate` | ＝ 帧命令 `history-annotate`：改一条历史注解 |
| `--history-branch` | ＝ 帧命令 `history-branch`：主线外清单 |
| `--history-browse` | ＝ 帧命令 `history-browse`：历史页的一列（多台机器合并为一列） |
| `--history-facts` | ＝ 帧命令 `history-facts`：会话事实 |
| `--history-find` | ＝ 帧命令 `history-find`：会话内查找 |
| `--history-image` | ＝ 帧命令 `history-image`：按引用取回一张图 |
| `--history-index` | ＝ 帧命令 `history-index`：会话骨架索引 |
| `--history-lines` | ＝ 帧命令 `history-lines`：按行号取回一段 |
| `--history-list` | ＝ 帧命令 `history-list`：历史页的平铺会话清单 |
| `--history-listing` | ＝ 帧命令 `history-listing`：本机的清单（按标记只返回有变化的部分） |
| `--history-page` | ＝ 帧命令 `history-page`：按字节分页读，出记录行 |
| `--history-read` | ＝ 帧命令 `history-read`：按字节分页读一份会话 |
| `--history-record` | ＝ 帧命令 `history-record`：这条会话的记录还在不在 |
| `--history-run` | ＝ 帧命令 `history-run`：一个子运行的记录 |
| `--history-search` | ＝ 帧命令 `history-search`：全文搜索 |
| `--history-search-merge` | ＝ 帧命令 `history-search-merge`：在各机器上搜索并合并结果 |
| `--history-tail` | ＝ 帧命令 `history-tail`：一份会话的末尾部分：客户端已有部分如何衔接，并附第一页正文 |
| `--history-turns` | ＝ 帧命令 `history-turns`：一轮的摘要 |
| `--history-user-inputs` | ＝ 帧命令 `history-user-inputs`：「人说过的话」清单 |
| `--hooks-diag` | ＝ 帧命令 `hooks-diag`：cc-bus 钩子诊断 |
| `--last-seen-read` | ＝ 帧命令 `last-seen-read`：读取离线机器上次的值 |
| `--last-seen-write` | ＝ 帧命令 `last-seen-write`：记录一台机器本次读取成功的结果（或清除该机器的记录） |
| `--login-out` | ＝ 帧命令 `login-out`：退出一个账号的登录（运行该 agent 声明的退出命令） |
| `--login-status` | ＝ 帧命令 `login-status`：查询一个账号是否已登录（运行该 agent 声明的状态命令） |
| `--machine-find` | ＝ 帧命令 `machine-find`：打的字是不是恰好一台（名字 · 本机 · ssh 配置的 Host · 名字后跟第几条） |
| `--machine-interrupts` | ＝ 帧命令 `machine-interrupts`：停 / 重启 / 更新 / 卸载一台的 cc-monitor 之前，会打断什么 |
| `--machines-read` | ＝ 帧命令 `machines-read`：读取本端的机器表 |
| `--machines-try` | ＝ 帧命令 `machines-try`：这组补丁若现在写入磁盘，机器表校验能否通过（不修改磁盘） |
| `--mcp-project-forget` | ＝ 帧命令 `mcp-project-forget`：不再列出 cc-monitor 改过、之后又被改过的一份项目 MCP 配置 |
| `--mcp-project-revert` | ＝ 帧命令 `mcp-project-revert`：把 cc-monitor 修改过的一份项目 MCP 配置恢复为修改前的原文 |
| `--mcp-read` | ＝ 帧命令 `mcp-read`：本机的 MCP 列表视图数据 |
| `--mcp-sync-apply` | ＝ 帧命令 `mcp-sync-apply`：在目标机器上写入该条目 |
| `--mcp-sync-preview` | ＝ 帧命令 `mcp-sync-preview`：在目标机器上预览安装后的条目 |
| `--mcp-sync-source` | ＝ 帧命令 `mcp-sync-source`：安装到其他机器时的来源条目 |
| `--md-doc` | ＝ 帧命令 `md-doc`：把一段 Markdown 原文解析为块树，两端按树排版（`as`：`prose` 按原文、`refs` 把相应段落解析为计划节点引用 · `tool_result` 先去掉 Read / Grep 的行号前缀） |
| `--monitor-board` | ＝ 帧命令 `monitor-board`：监控板（向各机器查询并合并：分组 · 组内顺序 · 组头 · 汇总说明） |
| `--monitor-board-here` | ＝ 帧命令 `monitor-board-here`：监控板中本机的各项（序号 · 是否存活 · 运行中的 agent 数；不识别的不返回） |
| `--outbox-ack` | ＝ 帧命令 `outbox-ack`：确认该会话尚未确认的结果，直到指定编号（含）：已确认的不再随视图数据携带 |
| `--outbox-adopt` | ＝ 帧命令 `outbox-adopt`：导入旧版界面本地存储中的待发送消息（原样字段，逐条校验结构，编号已存在的不改动；5.2.0 起提供，5.4.0 删除） |
| `--outbox-listed` | ＝ 帧命令 `outbox-listed`：提交会话所在机器上该会话列表中的编号（已送达的 · 排队中的）：已送达的移出待发送队列，回执先到的消息出现在列表中即移除 |
| `--outbox-say` | ＝ 帧命令 `outbox-say`：向一条会话发送一条消息：同一条消息沿用原编号，否则生成新编号放入待发送队列（落盘），并向会话所在机器提交一次；返回本次的结果（请求进行中该消息已有结果时立即返回） |
| `--outbox-view` | ＝ 帧命令 `outbox-view`：一条会话当前的待发送视图数据（推送帧丢失 · 未带消息体时重新请求） |
| `--outbox-withdraw` | ＝ 帧命令 `outbox-withdraw`：撤回待发送队列中的一条消息：已被拒绝的 · 从未提交出去的在本地移除，状态不明的在本地移除并如实报告，其余的标记为撤回中，并按编号向会话所在机器查询 |
| `--outcome` | ＝ 帧命令 `outcome`：按（命令名，编号）查询本机结果记录中的对应条目：已完成（原响应 ＋ 记录时刻）· 未见过 · 执行中 · 中途中断 |
| `--ping` | ＝ 帧命令 `ping`：存活检测：无载荷，返回 `ok` |
| `--place-self` | 部署：暂存区中新上传的二进制读取自身字节，确认自报版本是当前版本后才用 `rename(2)` 覆盖目标位置 `~/.cc-monitor/bin/ccm`，然后把自带的整套 ccm skill 安装到默认 agent 的用户级目录（安装失败不阻断）；返回 `{placed: true, build_id, skills}`；不在暂存区时返回 `outside_staging`；自报版本不是当前版本时返回 `not_self`，并立即删除暂存文件 |
| `--place-verdict` | ＝ 帧命令 `place-verdict`：是否放置本机的二进制 |
| `--plan-ack` | ＝ 帧命令 `plan-ack`：认可一条待审阅项（只记录在 cc-monitor；键带条目版本，版本变化后该项重新出现）；推送一帧 `changed {plan}`，带新的计数 |
| `--plan-ask` | ＝ 帧命令 `plan-ask`：打开「问图」对话框前的查询：后端拼好开头一句（别名对应的句子 ＋「看 {编号}「{标题}」：」），别名默认选中本机记录的问图用别名；传入别名时将其记录为问图用别名 |
| `--plan-cell-view` | ＝ 帧命令 `plan-cell-view`：一个节点的 agent 视角（agent 位于该节点时 pb 输出给它的内容，原样返回；点击时才运行 `pb dump --node`） |
| `--plan-command` | ＝ 帧命令 `plan-command`：以用户身份代为运行 pb 命令：`continue` · `pause`（开关自动继续，作用于整个工作区）· `adopt`（接管 `slice` 指定的仓库，若不是当前仓库则先切换）· `render`（pb 把整张图写入系统临时目录，返回页面路径）· `repo`（在 `workspace` 目录登记 `path` 指定的分片，带 `domain`；与已有分片冲突时只按名称切换）；调用方带有 agent 身份时不代为运行用户命令 |
| `--plan-files` | ＝ 帧命令 `plan-files`：文件窗口反查：该目录属于哪个分片的仓库、每个文件归属哪个节点（只查已读取过的工作区，不启动 pb） |
| `--plan-list` | ＝ 帧命令 `plan-list`：本机的 pb 工作区与分片（目录 ＝ 存活会话的工作目录 ∪ `dirs`，pb 自行向上查找工作区） |
| `--plan-new` | ＝ 帧命令 `plan-new`：新建计划对话框所需的信息：该目录可选的领域（`pb dump --domains`）· pb 向上找到的工作区 · 仓库位置 · 路径最后一段冲突的分片 · 要运行的 `pb repo …` 命令；pb 不可用 · 版本过旧写在响应中 |
| `--plan-pb-check` | ＝ 帧命令 `plan-pb-check`：检查一个路径能否作为 pb 使用（入口存在 · 可以启动），返回供人阅读的说明；在设置中保存 pb 路径前调用 |
| `--plan-read` | ＝ 帧命令 `plan-read`：一个工作区的成品（几个仓库的图 · 状态 · 权力范围 · 校验；负责人与 signer 对到会话；不带 agent_view） |
| `--plan-refs` | ＝ 帧命令 `plan-refs`：会话消息中提到的计划节点：按会话认领的块（否则按工作目录所在的分片）确定分片，把几段正文一次传给 pb 的 `dump --refs`，返回每段中的引用位置（UTF-16 下标 ＋ 编号后面的标题）；无法确定分片 · pb 不可用时每段为空 |
| `--plan-return` | ＝ 帧命令 `plan-return`：把用户的话投递给负责该节点的会话：后端拼成「人 · {编号} {标题}：{原话}」；无法识别会话时只提供复制，会话已结束时只提供复制或（`resume`）照常投递（投递时在本机恢复该会话），可投递时放入其输入队列；入队后记录一条已退回 |
| `--plan-unack` | ＝ 帧命令 `plan-unack`：取消一条认可（不存在也不报错）；推送一帧 `changed {plan}`，带新的计数 |
| `--plugin-install` | ＝ 帧命令 `plugin-install`：通过该 agent 的插件命令把一个插件安装到本机 |
| `--plugins-add` | ＝ 帧命令 `plugins-add`：把一个独立程序加入本机的插件列表（查询一次它的插件清单；路径或名称冲突时拒绝） |
| `--plugins-remove` | ＝ 帧命令 `plugins-remove`：从本机的插件列表中删除一项 |
| `--powershell-policy-set` | ＝ 帧命令 `powershell-policy-set`：把该版本 PowerShell 的执行策略设为当前用户 `RemoteSigned` |
| `--prefs-read` | ＝ 帧命令 `prefs-read`：读取本机的偏好设置 |
| `--prefs-set` | ＝ 帧命令 `prefs-set`：修改本机的偏好设置，写入后读回 |
| `--profiles-bases` | ＝ 帧命令 `profiles-bases`：「基于」下拉能选的几段（选了不成圈） |
| `--profiles-impact` | ＝ 帧命令 `profiles-impact`：这几处改动会让哪几段合下来变（改前改后） |
| `--profiles-read` | ＝ 帧命令 `profiles-read`：读回配置文件整份：每段自己写的几项 · 能不能用 · 链接还是终端函数 · 表单回填 |
| `--profiles-resolve` | ＝ 帧命令 `profiles-resolve`：一段合并后的合并表与「等于」行（可按未保存的表单计算） |
| `--profiles-write` | ＝ 帧命令 `profiles-write`：按条目改配置文件（手写的注释与排版留着），照它补链接 / 终端函数 |
| `--prose-hl` | ＝ 帧命令 `prose-hl`：拉一段正文的代码高亮 |
| `--pubkey-push` | ＝ 帧命令 `pubkey-push`：把本机公钥写入目标机器的 `authorized_keys` |
| `--quota-probe` | ＝ 帧命令 `quota-probe`：用指定账号查询一次额度 |
| `--quota-read` | ＝ 帧命令 `quota-read`：本机的额度记录 |
| `--resident-call` `[--stdin-line] --within-ms <毫秒> [--tz <IANA 名>]` | 向本机的后台服务发送一条帧命令（stdin 一行 `{cmd, args}`）：连接套接字、握手（关注列表为空）、发送请求、等待对应的响应，向 stdout 输出一行响应，退出码 0；后台服务返回失败时向 stderr 输出一行其失败信封，退出码 2；无服务监听时返回 `resident_absent`（不启动临时进程替代）；`--within-ms` 必填（等待时长由发起方决定，缺少时返回 `bad_args`），超时未响应时返回 `timed_out` |
| `--resident-ensure` `[--replace]` | 确保本机的后台服务正在监听：已在监听时返回 `{pid, replaced: false}`（pid 是套接字对端）；未在监听时启动一个分离的自身实例并返回 `{pid, replaced}`；`--replace` 仅在监听中的实例版本比自身旧时才停止并重新启动（只升级不降级） |
| `--resident-stop` `[--grace <秒>]` | 停止本机的后台服务：查询套接字的监听者 → SIGTERM → 宽限期（默认 35 秒）→ SIGKILL；返回 `{stopped: graceful\|killed\|not_running, pid, said}`（said 是已生成的说明文字，桌面端与界面原样显示） |
| `--rotation-facts` | ＝ 帧命令 `rotation-facts`：每个账号当前的状态信息 |
| `--rotation-join` | ＝ 帧命令 `rotation-join`：会话进哪个池子 |
| `--rotation-plan` | ＝ 帧命令 `rotation-plan`：本机使用的策略 |
| `--rotation-settings` | ＝ 帧命令 `rotation-settings`：改一份策略的设置 |
| `--rotation-strategies` | ＝ 帧命令 `rotation-strategies`：策略目录 |
| `--rotation-strategy-add` | ＝ 帧命令 `rotation-strategy-add`：加一份策略 |
| `--rotation-strategy-copy` | ＝ 帧命令 `rotation-strategy-copy`：复制一份策略 |
| `--rotation-strategy-delete` | ＝ 帧命令 `rotation-strategy-delete`：删一份策略 |
| `--rotation-strategy-rename` | ＝ 帧命令 `rotation-strategy-rename`：重命名策略 |
| `--rotation-strategy-rewrite` | ＝ 帧命令 `rotation-strategy-rewrite`：照编辑器重写一份策略 |
| `--rotation-strategy-tz` | ＝ 帧命令 `rotation-strategy-tz`：给策略设时区 |
| `--rotation-temp` | ＝ 帧命令 `rotation-temp`：会话侧的临时动作 |
| `--rotation-try` | ＝ 帧命令 `rotation-try`：试跑一份策略 |
| `--rotation-use-now` | ＝ 帧命令 `rotation-use-now`：立即使用该账号 |
| `--rotation-view` | ＝ 帧命令 `rotation-view`：一个会话 · 一份策略 · 本机某类 agent 账号池当前的轮换状态 |
| `--screen-act` | ＝ 帧命令 `screen-act`：点 · 拖 · 滚 · 按键 · 打字，可按 screen-look 的编号点（有人接手时不送） |
| `--screen-close` | ＝ 帧命令 `screen-close`：关一块屏 |
| `--screen-hands` | ＝ 帧命令 `screen-hands`：人在这块屏上录下的几份（steps.json · sop.md 的路径） |
| `--screen-launch` | ＝ 帧命令 `screen-launch`：在屏上起一个程序（经一个托管终端） |
| `--screen-list` | ＝ 帧命令 `screen-list`：本机存活的屏幕 |
| `--screen-look` | ＝ 帧命令 `screen-look`：这块屏此刻的样子：整屏截图的路径 · 有没有人接手 · 控件清单（编号给 screen-act） |
| `--screen-open` | ＝ 帧命令 `screen-open`：开一块屏（缺开屏要的程序当场拒） |
| `--screen-replay` | ＝ 帧命令 `screen-replay`：按用户录制的步骤回放，找不到目标时停在当前步骤 |
| `--screen-shot` | ＝ 帧命令 `screen-shot`：截取一张图（可指定区域），返回路径；可投递给该屏幕的所属会话 |
| `--screen-task` | ＝ 帧命令 `screen-task`：给该屏幕的操作者会话派发一项任务，返回回执编号 |
| `--screen-task-done` | ＝ 帧命令 `screen-task-done`：操作者回报一项任务：结论 · 步骤 · 截图写入该任务的目录，并投递回发起的会话 |
| `--screen-wait` | ＝ 帧命令 `screen-wait`：等画面不再变 · 等像这张图 |
| `--session-account` | ＝ 帧命令 `session-account`：本机若干会话所用的账号 |
| `--session-attachment-check` | ＝ 帧命令 `session-attachment-check`：开始传输前查询一次：本条消息的各个附件是否接受（上限 · 目录 · 工作目录是否可写） |
| `--session-attachment-commit` | ＝ 帧命令 `session-attachment-commit`：把暂存区里传完的一份落进会话工作目录下一个新的附件目录 |
| `--session-attachment-drop` | ＝ 帧命令 `session-attachment-drop`：删除会话工作目录下的一个附件目录（草稿中移除的那个附件） |
| `--session-commands` | ＝ 帧命令 `session-commands`：一条会话可用的斜杠命令与 Skill（内置 ＋ 本项目 ＋ 它所用账号的配置目录） |
| `--session-fork` | ＝ 帧命令 `session-fork`：从某条消息处分叉出一个新会话 |
| `--session-interrupt` | ＝ 帧命令 `session-interrupt`：中断一条会话的当前轮次（不进入输入队列、不更换持有者） |
| `--session-model` | ＝ 帧命令 `session-model`：切换模型（终端打开时向该 agent 发送对应的命令行，并从记录中读回切换结果；等待用户输入时不发送；终端已关闭时记录下来，下次恢复时按它启动） |
| `--session-open` | ＝ 帧命令 `session-open`：启动会话 · 恢复 · 附加（一个请求：放在哪里 ＋ 需要打开终端时要运行的命令行） |
| `--session-open-dir` | ＝ 帧命令 `session-open-dir`：起新会话前核一个目录：在不在 · 会用哪个终端名 |
| `--session-open-facts` | ＝ 帧命令 `session-open-facts`：起新会话那个框要的事实：最近目录 · 能放在哪几种 · 有哪几家 agent · 分叉时原会话的起法 |
| `--session-permission` | ＝ 帧命令 `session-permission`：切换权限模式（终端打开时按该 agent 的循环键，等待重绘并读回，直到切换到目标为止，最多循环一圈；等待用户输入时不按键；终端已关闭时记录下来，下次恢复时按它启动） |
| `--session-queue-cancel` | ＝ 帧命令 `session-queue-cancel`：从队列中移除一条尚未发送的消息 |
| `--session-queue-put` | ＝ 帧命令 `session-queue-put`：往一条会话投一句（排进那条会话的队；同 id 只入队一次，同一端按端序号保序） |
| `--session-queue-read` | ＝ 帧命令 `session-queue-read`：一条会话此刻的队列名单 |
| `--session-rewind-options` | ＝ 帧命令 `session-rewind-options`：编辑已发送的消息时，点击发送后提供哪些选项（如何回退 · 何时回退） |
| `--session-self` | ＝ 帧命令 `session-self`：我是哪条会话 · 在哪几组 · 组员有谁 |
| `--sessions-batch` | ＝ 帧命令 `sessions-batch`：跨多台机器处理一批会话（按机器分组执行，按原顺序合并结果说明） |
| `--sessions-needs` | ＝ 帧命令 `sessions-needs`：本机上需手动处理的会话清单 |
| `--sessions-needs-merge` | ＝ 帧命令 `sessions-needs-merge`：向各机器查询需手动处理的会话，合并为一个排序 |
| `--sessions-stop` | ＝ 帧命令 `sessions-stop`：停一批会话（逐个答，一个不成不挡下一个） |
| `--sessions-where` | ＝ 帧命令 `sessions-where`：一批会话各自位于本机的哪个终端 |
| `--set-launch` | ＝ 帧命令 `set-launch`：照存好的一组补足、逐条起：起之前写好组注解，一条不行不挡别的 |
| `--set-plan` | ＝ 帧命令 `set-plan`：补足一组会话的预览：每行已有几个 · 再起几个 · 进哪个组 · 起不了的原因 |
| `--skill-install-apply` | ＝ 帧命令 `skill-install-apply`：在目标机器上写入勾选的 skill 文件 |
| `--skill-install-plan` | ＝ 帧命令 `skill-install-plan`：在目标机器上判断 skill 能否安装 |
| `--skill-read` | ＝ 帧命令 `skill-read`：读取来源机器上的一个 skill |
| `--ssh-config-import` | ＝ 帧命令 `ssh-config-import`：批量导入预览 |
| `--status-line-preview` | ＝ 帧命令 `status-line-preview`：按本机当前的托管终端预览一条状态行模板 |
| `--tasks-list` | ＝ 帧命令 `tasks-list`：一个会话的任务列表 |
| `--terminal-end` | ＝ 帧命令 `terminal-end`：结束名单里的一个终端 |
| `--terminal-input` | ＝ 帧命令 `terminal-input`：往一个终端送字或送键（过身份门） |
| `--terminal-preview` | ＝ 帧命令 `terminal-preview`：抓一个终端的一屏（只抓一次，轮询归调用方） |
| `--terminal-release-input` | ＝ 帧命令 `terminal-release-input`：交还托管终端的输入 |
| `--terminal-ssh` | ＝ 帧命令 `terminal-ssh`：为一台机器打开终端时要运行的命令行 |
| `--terminal-take-input` | ＝ 帧命令 `terminal-take-input`：替自报的前端接管托管终端的输入 |
| `--terminals-board` | ＝ 帧命令 `terminals-board`：「终端」视图的列表（向各机器查询并合并：每台机器一组 · 四个筛选项的计数） |
| `--terminals-board-here` | ＝ 帧命令 `terminals-board-here`：本机「终端」视图的各行（只列 cc-monitor 启动的，已排序、文字已生成） |
| `--terminals-end` | ＝ 帧命令 `terminals-end`：跨多台机器结束一批终端（按机器分组执行，按原顺序合并结果说明） |
| `--terminals-list` | ＝ 帧命令 `terminals-list`：本机的终端列表（两种宿主结构相同，每行带宿主） |
| `--tmux-notify` `<backend_pid> <backend_starttime>` | 供 tmux 钩子调用：核对身份后通知正在运行的后端立即重新扫描 tmux；身份不符时静默退出，退出码 0；不访问文件系统 |
| `--translate-lang-read` | ＝ 帧命令 `translate-lang-read`：本机的目标语言与可选语言 |
| `--translate-lang-set` | ＝ 帧命令 `translate-lang-set`：修改本机的目标语言 |
| `--translate-set` | ＝ 帧命令 `translate-set`：这条会话开 · 关「译」（关了清掉没译成的账） |
| `--translate-want` | ＝ 帧命令 `translate-want`：屏上这几段要译文：有存的直接回，没有的攒一批去翻，翻好推 translate 主题 |
| `--unplace-self` | 卸载：暂存区中上传的二进制删除目标位置 `~/.cc-monitor/bin/ccm`（不校验身份），再删除自身；返回 `{removed: true\|false}`；不在暂存区时返回 `outside_staging` |

## 6. 两个前端共同读取的冻结字段

第二个前端按下列字段读取，缺少任一字段即把整帧视为损坏帧丢弃：不允许重命名、删除或更改类型，只允许新增字段；规则与判据见 [IPC-PROTOCOL.md](IPC-PROTOCOL.md) §7。

### 帧与请求信封

| 帧 | 字段 | 类型 |
|---|---|---|
| `hello` | `build_id` | string |
| `hello` | `host_arch` | string |
| `line` | `session_id` | string |
| `line` | `path` | string |
| `line` | `seq` | number |
| `line` | `byte_offset` | number |
| `line` | `record` | object |
| `overflow` | `said` | string |
| `live_card` | `sid` | string |
| `live_card` | `run` | string |
| `live_card` | `card` | number |
| `live_card` | `n` | number |
| `live_card` | `op` | string |
| `live_card` | `rid` | string |
| `live_card` | `phase` | string |
| `live_card` | `clipped` | bool |
| `live_card` | `blocks` | array |
| `reply` | `id` | string |
| `reply` | `ok` | bool |
| `reply` | `code` | string |
| `reply` | `said` | string |
| `reply` | `detail` | string |
| `reply` | `data` | object |
| `cancelled` | `id` | string |
| 请求信封 | `id` | string |
| 请求信封 | `cmd` | string |
| 请求信封 | `args` | object |
| 请求信封 | `within_ms` | number |

### 视图数据（字段目录中冻结的字段，路径表示方式同请求信封的 `view`）

| 视图数据 | 冻结的字段 |
|---|---|
| `record` | 全部字段（现有及今后新增的） |
| `read_row` | 全部字段（现有及今后新增的） |
| `session_added` | `sid` · `path` · `cwd` · `name` · `agent_kind` · `face.dot` · `face.life.activity` · `face.can.stop.can` · `face.settled` · `face.name` · `face.tone` · `face.can.model.can` · `face.can.model.why` · `face.can.permission.can` · `face.can.permission.why` · `background` |
| `session_status` | `sid` · `face.dot` · `face.life.activity` · `face.can.stop.can` · `face.settled` · `face.name` · `face.tone` · `face.can.model.can` · `face.can.model.why` · `face.can.permission.can` · `face.can.permission.why` |
| `session_left` | `sid` · `face.dot` · `face.life.by` · `face.settled` · `face.name` · `face.tone` · `face.can.model.can` · `face.can.model.why` · `face.can.permission.can` · `face.can.permission.why` |
| `quota_read` | `state` · `text` · `detail` · `names.slots.*` · `accounts[].account` · `accounts[].rows[][].text` · `accounts[].rows[][].tone` · `accounts[].warm.act` · `accounts[].warm.at` · `accounts[].warm.text` · `unseen[].account` · `unseen[].rows[][].text` · `unseen[].rows[][].tone` · `unseen[].warm.act` · `unseen[].warm.at` · `unseen[].warm.text` |
| `history_list` | `up.*.sessionId` · `up.*.label` · `up.*.atText` · `up.*.sectionText` · `up.*.projectPath` · `up.*.jsonlPath` · `up.*.agent` · `up.*.agentTag` · `up.*.face.dot` · `up.*.face.life.activity` · `up.*.face.settled` · `up.*.face.name` · `up.*.face.tone` · `up.*.face.can.model.can` · `up.*.face.can.model.why` · `up.*.face.can.permission.can` · `up.*.face.can.permission.why` · `up.*.starred` · `up.*.customTitle` · `up.*.hidden.by` · `up.*.hidden.said` · `held` · `whole` · `same` · `order[]` · `head.total` · `head.info.notice` |
| `groups_read` | `groups[].id` · `groups[].title` · `groups[].counts[].text` · `groups[].members[].sid` · `groups[].members[].facts.title` · `groups[].members[].facts.cwd` · `groups[].members[].face.dot` · `groups[].members[].face.name` · `groups[].members[].face.tone` · `pinned[].sid` · `pinned[].facts.title` · `pinned[].face.dot` · `machines[].read.is` · `machines[].read.why` |
