---
name: ccm-drive
description: 经 cc-monitor 驱动会话：新建会话执行任务、恢复、分叉、向某条会话发送一条消息、停止、中断当前轮次、切换模型与权限模式、答复它的待处理请求、向它的终端发送文字与按键、新建与修改分组、修改启动配置。均为写操作，动作类不自动重试。调用方式与写入语义见入口 `ccm`；查看会话在做什么见 `ccm-sessions`。触发场景——「新建一条会话做 X」「给 B 会话发一条消息」「停止 / 中断它」「切换模型 / 权限」「答复它的权限请求」「把这几条会话加入一个分组」。
---

# ccm-drive：驱动会话

调用方式、五种写入语义与结果未知时的处理见入口 `ccm`。这里的写命令大多是动作：请求已发出但未收到响应（`unsure`）时，先按编号用 `outcome` 查询结果或读回会话状态，不自动重试。

## 新建会话

1. `session-open`：一次请求说明会话在哪里、以何种方式启动。`what` 选一种：`new`（新建会话）、`resume`（按 `sid` 恢复）、`look`（查看一条运行中的会话）、`shell`（打开一个终端）；`account` 选择账号（跟随轮换、不指定账号、指定账号）；`run` 选择运行方式（托管、tmux、直接运行）；`local` 表示是否在本机。
2. `session-arrive`：等待新建的会话就绪（按 `sid`，或按工作目录 `cwd`），获取它的会话 ID。仅在流上可用。
3. 会话启动后要查看它在做什么，改用 `ccm-sessions`。

分叉：`session-fork {sid, uuid}` 从指定消息处分叉出一条新会话。启动别名与配置文件：用 `profiles-read` 读取，用 `profiles-write` 修改（带 `ifRev`，版本不一致时重新读取）；查看一条别名实际执行的命令：`ccm-print`。

## 向会话发送消息

- `session-queue-put`：排入该会话的输入队列，会话空闲时发送。带幂等键：`id` 由发起方生成（每条消息一个），结果未知时用同一个 `id` 重试，只会入队一次。
- `session-queue-read`：查看队列中当前排着的消息；`session-queue-cancel`：撤回一条尚未发送的消息。
- 不经队列、直接向终端输入：`terminal-input {sid, text, enter}`，发送单个按键时写 `key`。它是动作，输入前先用 `terminal-preview` 读取画面，把该画面的指纹放进 `seen_screen`，画面已变化时不发送。需要连续发送多次时，先用 `terminal-take-input` 取得输入权，发送完毕后用 `terminal-release-input` 交还。

## 停止、中断与切换

- `session-interrupt {sid}`：中断当前轮次（不进入输入队列、不更换输入权持有者）。动作。
- `sessions-stop {sids}`：停止一批会话，逐条返回结果，一条失败不影响下一条。幂等，可安全重试。
- `sessions-batch`：对跨多台机器的一批会话执行同一操作，按机器分组执行，按原顺序返回结果。
- 结束终端：`terminal-end`（单个）、`terminals-end`（一批）。
- `session-model {sid, model}`（可带 `effort`）与 `session-permission {sid, mode}`：幂等。对运行中的会话立即切换，直到读回确认为止；会话等待用户操作时不发送，响应中如实说明；终端已关闭时先记录，恢复会话时再应用。
- 可用的斜杠命令与 skill：`session-commands {sid}`。

## 答复待处理请求

`needs-answer`：答复一条待处理请求。条件写入：带上读到的版本，以第一个到达的答复为准；已在别处答复时返回「别处已答」，按它的 `said` 转述，不再答复。仅在流上可用。

## 分组

`groups-write`：`{op: "make", name}` 新建分组、`{op: "rename", id, name}` 重命名、`{op: "dissolve", id}` 解散，并分发到各机器。动作。读取分组见 `ccm-sessions` 中的 `groups-read`。

## 打开终端

`terminal-ssh`：获取为某台机器打开终端所需运行的命令行（只读，获取后按它执行）。

## 命令

<!-- 命令卡片（生成物：由登记处的去处表 `AUDIENCE` 与登记行生成，勿手改；重新生成见 `tests/backend/stream/skill_map_tests.rs`） -->
- `groups-write` · 动作 · 仅在流上可用：新建分组 · 重命名 · 解散 · 嵌套 · 侧栏拖动与关闭，分发到各分片。请求参数 `{ "op": "make", name: string } | { "op": "make_for", items: Array<{ machine: string, sid: string }> } | { "op": "rename", id: string, name: string } | { "op": "dissolve", id: string } | { "op": "nest", id: string, into?: string } | { "op": "bar_move", what: ({ "is": "tabs", items: Array<{ machine: string, sid: string }> } | { "is": "group", id: string }), to: ({ "is": "before", item: { machine: string, sid: string } } | { "is": "after", item: { machine: string, sid: string } } | { "is": "into", group: string } | { "is": "onto", item: { machine: string, sid: string } } | { "is": "top" }) } | { "op": "dismiss", items: Array<{ machine: string, sid: string }> }`
- `needs-answer` · 条件写入（`ask`） · 仅在流上可用：回答一条挂起的待处理请求（`needs.ask`）：第一个答案生效，其余返回「别处已答」（`gone` ＋ 说明）。请求参数 `{ sid: string, ask: string, choice: string, note?: string | null, picks?: { [key in string]: ({ options?: Array<string>, text?: string | null }) } | null }`
- `session-fork` · 动作：从某条消息处分叉出一个新会话。请求参数 `{ sid: string, uuid: string }`
- `terminal-ssh` · 只读：为一台机器打开终端时要运行的命令行。请求参数 `{ machine: string, command?: string, cwd?: string | { b16: string }, sid?: string }`
- `terminals-end` · 幂等：跨多台机器结束一批终端（按机器分组执行，按原顺序合并结果说明）。请求参数 `{ items: Array<{ machine: string, terminal: string }>, client?: string }`
- `terminal-input` · 动作：往一个终端送字或送键（过身份门）。请求参数 `{ terminal?: string, sid?: string, text?: string, enter?: boolean, key?: string, seen_screen?: string, client?: string }`
- `terminal-take-input` · 幂等：替自报的前端接管托管终端的输入。请求参数 `{ terminal: string, client?: string }`
- `terminal-release-input` · 幂等：交还托管终端的输入。请求参数 `{ terminal: string, client?: string }`
- `session-interrupt` · 动作：中断一条会话的当前轮次（不进入输入队列、不更换持有者）。请求参数 `{ sid: string, client?: string }`
- `terminal-end` · 幂等：结束名单里的一个终端。请求参数 `{ terminal?: string, sid?: string, client?: string }`
- `session-commands` · 只读：一条会话可用的斜杠命令与 Skill（内置 ＋ 本项目 ＋ 它所用账号的配置目录）。请求参数 `{ sid: string }`
- `session-model` · 幂等：切换模型（终端打开时向该 agent 发送对应的命令行，并从记录中读回切换结果；等待用户输入时不发送；终端已关闭时记录下来，下次恢复时按它启动）。请求参数 `{ sid: string, model: string, client?: string, effort?: string }`
- `session-permission` · 幂等：切换权限模式（终端打开时按该 agent 的循环键，等待重绘并读回，直到切换到目标为止，最多循环一圈；等待用户输入时不按键；终端已关闭时记录下来，下次恢复时按它启动）。请求参数 `{ sid: string, mode: string, client?: string }`
- `sessions-stop` · 幂等：停一批会话（逐个答，一个不成不挡下一个）。请求参数 `{ sids: Array<string>, client?: string }`
- `sessions-batch` · 幂等：跨多台机器处理一批会话（按机器分组执行，按原顺序合并结果说明）。请求参数 `{ op: ("stop" | { "start": { run: ("managed" | "tmux" | "direct") } } | { "move": { join?: { id: string, name: string, made: number, named: number, nameRev?: number, parent?: string, parented?: number, parentRev?: number } | null, leave?: string | null } } | "pin" | "unpin"), items: Array<{ machine: string, sid: string }>, client?: string }`
- `session-open` · 动作：启动会话 · 恢复 · 附加（一个请求：放在哪里 ＋ 需要打开终端时要运行的命令行）。请求参数 `{ what: ({ "kind": "new" } & { agent: string, cwd: string, tmuxName?: string, command?: string, fork?: { sid: string, uuid: string }, prompt?: string, model?: string, effort?: string, permissionMode?: string, noRotation?: boolean, alias?: string } | { "kind": "resume", sid: string } | { "kind": "look", sid?: string, session?: string } | { "kind": "shell", session?: string, cwd?: string }), account?: ({ "kind": "follow" } | { "kind": "base" } | { "kind": "named", name: string }), run?: ("managed" | "tmux" | "direct"), local: boolean, ticket?: string, client?: string }`
- `session-arrive` · 只读 · 仅在流上可用：等起好的会话报到。请求参数 `{ by: ({ "kind": "sid", sid: string } | { "kind": "cwd", cwd: string }), since: number, session: string | null, host: ("tmux" | "managed") | null }`
- `session-queue-put` · 带幂等键（`id`）：往一条会话投一句（排进那条会话的队；同 id 只入队一次，同一端按端序号保序）。请求参数 `{ machine: string, sid: string, id: string, end: string, text: string, attachments?: Array<string>, rewind?: ({ to: string, how: "conversation" | "code_and_conversation", when: "after_turn" | "now" }) }`
- `session-queue-cancel` · 幂等：从队列中移除一条尚未发送的消息。请求参数 `{ machine: string, sid: string, id: string }`
- `session-queue-read` · 只读：一条会话此刻的队列名单。请求参数 `{ machine: string, sid: string }`
- `profiles-read` · 只读：读回配置文件整份：每段自己写的几项 · 能不能用 · 链接还是终端函数 · 表单回填。无参数
- `profiles-write` · 动作：按条目改配置文件（手写的注释与排版留着），照它补链接 / 终端函数。请求参数 `{ changes: Array<({ "op": "set", was: string | null, form: ({ name: string, from: string | null, account: ({ "kind": "account", name: string } | { "kind": "base" }) | null, tmux: { mode: ProfileTmuxMode, name: string } | null, cwdIf: Array<{ at: string, to: string }> | null, cwd: string | null, agent: string | null, args: string | null, launcher: string | null, tmuxSize: string | null, detach: boolean, tab: ("show" | "hide") | null, tabGroup: string | null, say: string | null }) } | { "op": "remove", name: string, children?: ("reparent" | "cascade") } | { "op": "saveSet", was: string | null, set: ({ name: string, rows: Array<({ cwd: string, alias: string, n: number, tabGroup: string | null })> }) } | { "op": "removeSet", name: string })>, ifRev: string | null }`
- `ccm-print` · 只读 · 仅在流上可用：一条别名实际会执行什么。请求参数 `{ args: Array<string> }`
<!-- /命令卡片 -->
