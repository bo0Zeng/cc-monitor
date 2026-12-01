---
name: ccm
description: cc-monitor 后端（ccm）的入口：如何调用命令、如何读响应与错误、五种写入语义如何区分、写入前先运行哪条预演、某项任务该读哪份任务 skill。经 cc-monitor 查询会话、驱动会话、管理账号与额度、操作各机器上的文件、管理机器、安装 MCP 与 skill、读取计划、在会话之间收发消息时，先读本 skill，再按插件地图选读对应的任务 skill。触发场景——「用 ccm 做 X」「cc-monitor 能不能 X」「调用后端命令」「ccm -- --某命令」。
---

# ccm：cc-monitor 后端的入口

## 两种调用方式

两种方式的输出都是一行 JSON：

- 提供 CLI 接口的命令：`ccm -- --<命令>`，参数是一段 JSON，从 stdin 读取。
- 仅在流上可用的命令（命令卡片上标「仅在流上可用」）：向本机运行中的后端守护进程发请求，`ccm -- --resident-call --stdin-line --within-ms <毫秒>`，stdin 写一行 `{"cmd": "<命令>", "args": {…}}`。

命令卡片每条一行，依次为：命令名、写入语义、一句话说明、请求参数的单行写法、`--view` 可选的视图数据。卡片位于各任务 skill 中，归属见插件地图。

<!-- 命令：commands resident-call（生成物：照 `ccm -- --commands` 现打，勿手改；重打见 `tests/backend/stream/catalog_tests.rs`） -->
- `ccm -- --commands` `[--feature <功能>] [--reads] [--agent]`：列出全部命令及其用途：向 stdout 输出一行 `{commands: [{cmd?, cli?, usage?, what, args?, tier?, feature?}]}`（`cmd` 帧命令名 · `cli` 子命令 · `what` 一句话说明 · `args` 是否接受参数 · `tier` 写入语义：`read` 只读 · `target` 幂等 · `cas` 条件写入 · `keyed` 带幂等键 · `action` 动作 · `feature` 所属功能；仅在流上可用的命令没有 `cli`，CLI 独有的命令没有 `cmd` 与 `tier`）；筛选条件可叠加：`--feature` 只列出该功能的命令 · `--reads` 只列出 `tier` 为 `read` 的命令 · `--agent` 只列出 agent 可用的命令
- `ccm -- --resident-call` `[--stdin-line] --within-ms <毫秒> [--tz <IANA 名>]`：向本机的后台服务发送一条帧命令（stdin 一行 `{cmd, args}`）：连接套接字、握手（关注列表为空）、发送请求、等待对应的响应，向 stdout 输出一行响应，退出码 0；后台服务返回失败时向 stderr 输出一行其失败信封，退出码 2；无服务监听时返回 `resident_absent`（不启动临时进程替代）；`--within-ms` 必填（等待时长由发起方决定，缺少时返回 `bad_args`），超时未响应时返回 `timed_out`
<!-- /命令 -->

## 响应与错误

- 成功时，stdout 输出一行响应，退出码 0。失败时，stderr 输出一行 `{code, said, detail}`（个别错误码另带 `data`），退出码 2。
- 分支判断只看 `code`。`said` 是后端写好的说明，转述给用户时原文引用；`detail` 是原始错误信息，供排查使用。
- 常见错误码与处理：
  - `bad_args`：请求参数结构不对。对照卡片上的参数写法修改，`detail` 指出是哪个字段。
  - `unknown_command`：目标机器上的后端没有该命令（版本不同）。先 `ping`，再查看 `--commands`。
  - `unknown_machine`：机器名不在机器表中；`data` 附带可选的名字，改用其中之一后重新请求。这不是离线，等待无用。
  - `unreachable`：未连接到目标机器，请求未发出，可以重试。
  - `unsure`：请求已发出，但未收到响应，无法确定目标机器是否已执行。只读命令照常重试；写命令按写入语义处理：幂等的直接重试，带幂等键的用同一个键重试，动作类按编号用 `outcome` 查询结果。
  - `feature_off`：目标机器关闭了提供该命令的插件，`said` 说明是哪个插件。
  - `resident_absent`：本机的后端守护进程未运行，无法调用仅在流上可用的命令。
  - `timed_out`：`--within-ms` 指定的时限已到。

## 五种写入语义：按语义判断，不按命令名

每张卡片都标有写入语义。命令名看似只读，不一定只读（`quota-probe` 会用账号发一次请求，属于动作），一律按写入语义判断：

| 写入语义 | 重试一次 | 结果未知时 |
|---|---|---|
| 只读 | 幂等，可安全重试 | 重新查询 |
| 幂等 | 可安全重试：执行两次与执行一次效果相同 | 直接重试 |
| 条件写入（卡片上标出携带版本的字段） | 携带上次读到的版本；版本不一致时返回 `stale` 一类的错误码 | 重新读取以获得新版本，再判断是否写入 |
| 带幂等键（卡片上标出幂等键字段） | 幂等键由发起方生成；用同一个键重试，返回首次执行的结果 | 用同一个键重试 |
| 动作（非幂等） | 不得自动重试 | 按编号用 `outcome` 查询结果；仍无法确定时，如实报告「结果未知」 |

## 写入前先运行配对的预演

有预演的写命令，先运行预演、确认它将修改什么，再提交写命令；预演返回的版本（`token` 一类）原样传给写命令，版本不一致时重新预演：

| 预演 | 写入 |
|---|---|
| `ext-uninstall-preview` | `ext-uninstall-apply` |
| `ext-hub-preview` | `ext-hub-apply` |
| `machines-try` | `machines-set` |
| `machine-interrupts` | `deploy-install` · `deploy-uninstall` · `machine-stop`（先查看会中断什么） |
| `rotation-try` | 安装策略的几条命令（见 `ccm-rotation`） |

## 目标机器、等待时长与时区

- 目标机器：请求参数中的机器字段（`origin`、`machine`、`from` / `to`）填写机器表中的机器名；本机写 `"<local>"`（指本机，不等于「默认」）。机器表中有哪些机器，用 `machines-read` 查询。
- 等待时长：`--within-ms <毫秒>` 表示本次请求愿意等待的时间。仅在流上可用的命令必须提供；需要建立连接或等待远程机器的命令应给足时间（几十秒）。
- 时区：响应中已格式化的时间按本机时钟显示；读者在其他时区时，加 `--tz <IANA 名>`。

## 响应过大时：筛选字段与分页

- 筛选字段：卡片上标有 `--view` 可选的视图数据时，该命令才接受 `--view`。`--view agent` 表示使用预先登记的面向 agent 的筛选（去掉按钮、语气、排好的行和增量同步标记）；自定义保留的字段写 `--view '{"cells": {"<视图数据>": ["<路径>", …]}}'`，自定义去掉的字段写 `--view '{"omit": {"<视图数据>": ["<路径>", …]}}'`。其他命令带 `--view` 会返回 `bad_args`。
- 分页：截断的列表旁带有 `{total, exact, next}`。`exact: false` 表示 `total` 只是下界；有下一页时，把 `next` 原样放进下一次请求的 `after`。没有 `next` 表示已到末页。不要把部分结果当作完整结果使用。
- `--text`：只把响应中已写好的 `text` 与 `rows` 拼成供人阅读的文本。判断、分页、取 ID 一律使用 JSON。

## 插件地图

每个插件一行：适用场景，以及该任务应读的 skill。标「—」的插件只供界面使用，没有面向 agent 的命令。

<!-- 功能地图（生成物：由 `FEATURES` 生成，勿手改；重新生成见 `tests/backend/stream/skill_map_tests.rs`） -->
| 插件 | 适用场景 | 对应 skill |
|---|---|---|
| `sessions` | 看会话、起 · 恢复 · 分叉会话、读记录、答批准与需手动、往会话里说一句、终端与历史搜索、起法别名与配置文件 | `ccm-sessions` · `ccm-drive` |
| `accounts` | 多个账号：账号与登录、额度记录与额度窗口激活、轮换策略、中继 | `ccm-rotation` · `ccm-quota` |
| `files` | 各机器上的文件：列出 · 读取 · 写入 · 搜索 · 在两台机器之间传输 | `ccm-files` |
| `machines` | 机器：添加机器、连接远程机器、安装 · 卸载后端、后台服务、cc-monitor 在各机器上写入过的文件 | `ccm-machines` |
| `bus` | cc-bus：会话之间发信 · 收信 · 看谁在线（命令行入口 `cc-bus <动词>`） | `cc-bus` |
| `screens` | 远程屏幕：在一台机器上打开一块虚拟屏幕，查看 · 点击 · 输入文字 · 等待画面，用户可随时接管 | `ccm-screens` |
| `plan` | planned-build 的计划：读图 · 认领 · 交回 · 跑 pb 的命令 | `ccm-plan` |
| `assets` | MCP · skill · 各 agent 的插件：各机器上有什么、安装到哪台机器、卸载 | `ccm-assets` |
| `translate` | 翻译：把会话中 agent 已完成的回复翻译成本机的目标语言并保存，两端共享同一份译文，可随时切回原文 | — |
<!-- /功能地图 -->

## 入口自身的命令

存活检测、查询「当前是哪条会话、属于哪些组」，以及动作类写命令结果未知时按编号查询结果：

<!-- 命令卡片（生成物：由登记处的去处表 `AUDIENCE` 与登记行生成，勿手改；重新生成见 `tests/backend/stream/skill_map_tests.rs`） -->
- `ping` · 只读：存活检测：无载荷，返回 `ok`。无参数
- `outcome` · 只读：按（命令名，编号）查询本机结果记录中的对应条目：已完成（原响应 ＋ 记录时刻）· 未见过 · 执行中 · 中途中断。请求参数 `{ cmd: string, key: string }`
- `session-self` · 只读：我是哪条会话 · 在哪几组 · 组员有谁。请求参数 `{}`
<!-- /命令卡片 -->

<!-- 信封与协议级码（生成物：由 `wire::Request` · `cli_words::SUBCOMMAND_OPTIONS` · `PROTOCOL_CODES` 生成，勿手改；重新生成见 `tests/backend/protocol_doc_gen.rs`） -->
## 信封与协议级码

流上：请求为一行 JSON（字段见下表）；响应为一帧 `reply`：成功时为 `ok: true` ＋ `data`（无返回值时省略），失败时为 `ok: false` ＋ `code` · `said` · `detail`（个别错误码另带 `data`）。
CLI：成功时向 stdout 输出一行响应（即流上的 `data`），退出码 0；失败时向 stderr 输出一行 `{code, said, detail}`（个别错误码另带 `data`），退出码 2。

请求信封：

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

CLI 子命令支持的选项（可出现在任意位置）：`--args-b64` · `--grace` · `--replace` · `--stdin-line` · `--text` · `--tz` · `--view` · `--within-ms`。与请求信封字段同名同义的：`--tz` ＝ `tz` · `--view` ＝ `view` · `--within-ms` ＝ `within_ms`；请求参数二选一：stdin（`--stdin-line` 表示读到第一个换行为止）或 `--args-b64 <base64 编码的 JSON>`；`--text` 表示把响应转为供人阅读的文本。

协议级错误码（与具体命令无关；命令自身的错误码列在各命令下）：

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
<!-- /信封与协议级码 -->
