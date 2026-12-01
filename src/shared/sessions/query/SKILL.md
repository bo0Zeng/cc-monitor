---
name: ccm-sessions
description: 经 cc-monitor 查询会话：哪条会话在做什么、做过什么、卡在哪里、修改过哪些文件、哪条会话中提到过 X、它当前在哪个终端、画面上显示什么。以只读为主（另可修改一条历史注解）。调用方式、响应与写入语义见入口 `ccm`。触发场景——「那个会话在做什么」「它做了什么 / 卡在哪里」「搜索哪个会话提到过 X」「看看它的终端」「本机有哪些会话」。
---

# ccm-sessions：查询会话

调用方式、错误处理、`--view` 与分页见入口 `ccm`。机器字段填写机器表中的名字，本机写 `"<local>"`。

## 先找到目标会话

- 已知会话 ID：直接用 `history-facts {sid}` 查询，响应中的 `path` 就是该会话记录的路径，后续几条命令都按 `path` 查询。
- 未知会话 ID：`history-list` 列出指定机器（`origin`）上的会话，`query` 按标题筛选，`within_days` 限定天数，`sort` 选择按活动时间还是创建时间排序；`range: {from, limit}` 取一页，`head.total` 是总数。
- 按内容查找：`history-search {query}` 跨会话全文搜索；`within_days` 限定天数，`scope` 限定只搜用户消息（`user`）、agent 消息（`assistant`）或报告（`report`）；`limit` 是本次请求总共返回的段数，`session_limit` 是每条会话最多返回的段数。截断的列表带有 `{total, exact, next}`，取下一页时把 `next` 放进 `after`。
- 只想知道当前会话是哪一条：用入口的 `session-self`。

## 会话在做什么、做过什么

由粗到细，信息足够即可停止：

1. `history-facts {sid}`：一份事实摘要（运行中的后台命令、修改过的文件 `touchedFiles`、使用的模型、agent、通知）。大会话的 agent 与通知列表很长，可带 `--view agent`，或自行筛选字段，例如只保留 agent 的会话 ID 与标题。
2. `history-turns {path, limit}`：按轮次的摘要，分小页读取（`limit` 取 10 左右）；响应中的 `next` 是下一页的起点（放进 `from`），`null` 表示已到末页。
3. `history-tail {path, n}`：最近 `n` 条，查看会话当前停在哪里。
4. 需要原文时才读取：`history-lines {path, from, until}`（按行号），或 `history-page`、`history-read`（按字节）；工具结果的原文很长，可用 `--view` 去掉。

在会话中查找一句话：`history-find {path, query}`。查看结构（有哪些轮次、各在哪一行）：`history-index`。只要用户说过的话：`history-user-inputs`。agent 的运行记录：`history-run`。主线之外的分支：`history-branch`。任务列表：`tasks-list`。

## 会话当前在哪、画面上是什么

- `sessions-where {sids}`：一批会话各在本机的哪个终端中。
- `terminal-preview {sid}` 或 `{terminal}`：读取一次画面；需要等待画面变化时隔一段时间再读取，不要连续读取。
- `terminals-list`：本机的终端列表；`terminals-board`：各机器的终端汇总。
- `monitor-board`：各机器的会话监控面板（分组、排序、汇总说明），可快速查看哪些会话在运行、哪些在等待用户。
- `groups-read`：各机器的分组汇总；`session-account`：本机各会话分别使用哪个账号。

## 历史注解

`history-annotate`：修改一条历史注解（幂等，可安全重试）。

## 命令

<!-- 命令卡片（生成物：由登记处的去处表 `AUDIENCE` 与登记行生成，勿手改；重新生成见 `tests/backend/stream/skill_map_tests.rs`） -->
- `history-annotate` · 幂等：改一条历史注解。请求参数 `{ sid: string, patch: ({ starred?: boolean | null, customTitle?: string | null, autoAnswer?: { afterMin: number, say?: string } | null, pinned?: boolean | null }) }`
- `groups-read` · 只读 · 仅在流上可用：向各机器查询分组部分并合并（含会话侧栏）。请求参数 `{}`
- `history-list` · 只读：历史页的平铺会话清单。请求参数 `{ origin: string, sid?: string, query?: string, sort?: ("activity" | "created"), within_days?: number, hidden?: boolean, held?: string, range?: { from: number, limit: number } }`。`--view` 可选：`history_list`
- `history-search` · 只读：全文搜索。请求参数 `{ query: string, include_tools?: boolean, scope?: ("user" | "assistant" | "report"), within_days?: number, limit?: number, titles?: boolean, session_limit?: number, after?: number }`
- `history-run` · 只读：一个子运行的记录。请求参数 `{ parent: string, run?: string, tool?: string, from?: number | null, tail?: boolean | null, before?: number | null }`。`--view` 可选：`record`
- `history-lines` · 只读：按行号取回一段。请求参数 `{ path: string, from?: number | null, until?: number | null }`。`--view` 可选：`record`
- `history-read` · 只读：按字节分页读一份会话。请求参数 `{ path: string, offset?: number | null, until?: number | null }`。`--view` 可选：`read_row` · `record`
- `history-page` · 只读：按字节分页读，出记录行。请求参数 `{ path: string, offset?: number | null, until?: number | null, seq?: number | null }`。`--view` 可选：`record`
- `history-turns` · 只读：一轮的摘要。请求参数 `{ path: string, from?: number | null, cover?: number | null, to?: number | null, limit?: number | null }`
- `history-facts` · 只读：会话事实。请求参数 `{ path: string, limit?: number, after?: { children?: number, notices?: number, touchedFiles?: number } } | { sid: string, limit?: number, after?: { children?: number, notices?: number, touchedFiles?: number } }`。`--view` 可选：`facts`
- `history-branch` · 只读：主线外清单。请求参数 `{ path: string, from?: number | null, limit?: number | null }`
- `history-find` · 只读：会话内查找。请求参数 `{ path: string, query: string, include_tools?: boolean, scope?: ("user" | "assistant" | "report"), limit?: number | null, skip?: number | null }`
- `history-index` · 只读：会话骨架索引。请求参数 `{ path: string, offset?: number | null, until?: number | null, limit?: number | null }`
- `history-user-inputs` · 只读：「人说过的话」清单。请求参数 `{ path: string, from?: number | null, limit?: number | null }`
- `history-tail` · 只读：一份会话的末尾部分：客户端已有部分如何衔接，并附第一页正文。请求参数 `{ path: string, n: number, held?: { path: string, next: number, next_byte: number, mark: string } }`。`--view` 可选：`read_row` · `record`
- `tasks-list` · 只读：一个会话的任务列表。请求参数 `{ sid: string }`
- `terminals-list` · 只读：本机的终端列表（两种宿主结构相同，每行带宿主）。请求参数 `{ client?: string }`。`--view` 可选：`terminals_list`
- `terminals-board` · 只读：「终端」视图的列表（向各机器查询并合并：每台机器一组 · 四个筛选项的计数）。请求参数 `{ machines: Array<string>, client?: string }`
- `monitor-board` · 只读：监控板（向各机器查询并合并：分组 · 组内顺序 · 组头 · 汇总说明）。请求参数 `{ sessions: Array<{ machine: string, sid: string }> }`
- `terminal-preview` · 只读：抓一个终端的一屏（只抓一次，轮询归调用方）。请求参数 `{ terminal?: string, sid?: string, color?: boolean, scrollback?: number }`
- `sessions-where` · 只读：一批会话各自位于本机的哪个终端。请求参数 `{ sids: Array<string>, client?: string }`
- `session-account` · 只读：本机若干会话所用的账号。请求参数 `{ sids: Array<string> }`
<!-- /命令卡片 -->
