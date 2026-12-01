---
name: ccm-plan
description: 经 cc-monitor 读取 planned-build 的计划：本机有哪些工作区与片（slice）；一个工作区的图、状态、权力范围与负责人；某个节点在 agent 视角下的内容；认可或撤销一条待审阅条目；把一条消息退回给负责该节点的会话；以用户身份代为执行 pb 的开关与登记命令。调用方式与写入语义见入口 `ccm`。触发场景——「读一下计划」「这个节点归谁负责」「退回给负责人」「继续 / 暂停自动继续」「认可这一条」。
---

# ccm-plan：计划

调用方式与五种写入语义见入口 `ccm`。这几条命令都要启动一次 pb，较慢的需要一两秒；`--within-ms` 应给足。

## 读取

1. `plan-list`：本机的工作区与片（目录取自运行中会话的工作目录，由 pb 自己向上查找工作区）。`fresh: true` 表示已识别过的目录也重新向 pb 查询。
2. `plan-read {workspace}`：一个工作区的完整内容：各仓库的图、状态、权力范围、校验结果，负责人与确认人对应到会话。
3. `plan-cell-view {workspace, slice, id}`：某个节点的 agent 视角，即 agent 站在该节点时 pb 输出给它的内容，不做修改。

## 待审阅条目：认可与撤销

`plan-ack {workspace, slice, key}`：认可一条（`key` 包含条目版本，版本变化后该条目会重新出现）；`plan-unack` 撤销认可。只记录在 cc-monitor 中，计划仓库不做任何改动。写入语义：幂等。

## 退回给负责人

`plan-return {workspace, slice, id, text, key}`：把一条消息投递给负责该节点的会话（`to: "signer"` 表示投递给确认人）。后端拼好「用户 · 编号 标题：原文」，可以投递时排入该会话的输入队列；该会话已结束时只提供复制，带 `resume: true` 才在本机恢复它再投递。写入语义：带幂等键，`key` 由发起方生成，结果未知时用同一个 `key` 重试。

## 代为执行 pb 命令

`plan-command {workspace, cmd}`：以用户身份代为执行 `continue`、`pause`（开关自动继续，作用于整个工作区）、`adopt`（接管 `slice` 对应的仓库）、`render`（渲染整张图，返回页面路径）、`repo`（在 `workspace` 中登记 `path` 对应的片，需带 `domain`）。写入语义：动作。发起方自身带有 agent 身份时，不代为执行这几条用户命令。

## 命令

<!-- 命令卡片（生成物：由登记处的去处表 `AUDIENCE` 与登记行生成，勿手改；重新生成见 `tests/backend/stream/skill_map_tests.rs`） -->
- `plan-list` · 只读：本机的 pb 工作区与分片（目录 ＝ 存活会话的工作目录 ∪ `dirs`，pb 自行向上查找工作区）。请求参数 `{ fresh?: boolean | null }`
- `plan-read` · 只读：一个工作区的成品（几个仓库的图 · 状态 · 权力范围 · 校验；负责人与 signer 对到会话；不带 agent_view）。请求参数 `{ workspace: string }`
- `plan-cell-view` · 只读：一个节点的 agent 视角（agent 位于该节点时 pb 输出给它的内容，原样返回；点击时才运行 `pb dump --node`）。请求参数 `{ workspace: string, slice: string, id: string }`
- `plan-command` · 动作：以用户身份代为运行 pb 命令：`continue` · `pause`（开关自动继续，作用于整个工作区）· `adopt`（接管 `slice` 指定的仓库，若不是当前仓库则先切换）· `render`（pb 把整张图写入系统临时目录，返回页面路径）· `repo`（在 `workspace` 目录登记 `path` 指定的分片，带 `domain`；与已有分片冲突时只按名称切换）；调用方带有 agent 身份时不代为运行用户命令。请求参数 `{ workspace: string, cmd: "continue" | "pause" | "adopt" | "render" | "repo", slice?: string | null, path?: string | null, domain?: string | null }`
- `plan-ack` · 幂等：认可一条待审阅项（只记录在 cc-monitor；键带条目版本，版本变化后该项重新出现）；推送一帧 `changed {plan}`，带新的计数。请求参数 `{ workspace: string, slice: string, key: string }`
- `plan-unack` · 幂等：取消一条认可（不存在也不报错）；推送一帧 `changed {plan}`，带新的计数。请求参数 `{ workspace: string, slice: string, key: string }`
- `plan-return` · 带幂等键（`key`）：把用户的话投递给负责该节点的会话：后端拼成「人 · {编号} {标题}：{原话}」；无法识别会话时只提供复制，会话已结束时只提供复制或（`resume`）照常投递（投递时在本机恢复该会话），可投递时放入其输入队列；入队后记录一条已退回。请求参数 `{ workspace: string, slice: string, id: string, text: string, key: string, to?: "owner" | "signer", client?: string | null, resume?: boolean | null }`
<!-- /命令卡片 -->
