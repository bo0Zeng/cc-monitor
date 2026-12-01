---
name: ccm-quota
description: 让本机各 Claude 订阅账号的 5 小时额度窗口尽早开始计时：窗口未在计时（已过期，或从未采到用量）时用该账号发送一条最短的消息，之后按最早的重置时刻自动唤醒再检查。也涵盖额度与账号相关的后端命令：读取额度记录、实时探测一个账号、查询会话使用的账号、立即切换账号、登录状态、账号库。触发场景——「让各账号的 5h 窗口早点开始」「未在计时就发一句」「看看各账号几点重置」「quota-warm」「帮我管额度 / 轮换顺序」「各账号还剩多少」「现在换到哪个账号」「账号登录了没有」。
---

# ccm-quota：窗口未在计时就发送一条

5 小时窗口从该账号发出第一条消息时才开始计时；无人发送，窗口就不会开启，也没有重置时刻。窗口开得早，到点重置也早，使用时额度更可能是满的。

**前提**：本机已安装 cc-monitor，且其后端与中继正在运行（额度记录由中继记下，账号来自账号库）。本 skill 随扩展页「ccm」一行一起安装（安装整套 ccm skill）。cc-monitor 不会启动或常驻运行本 skill，它只用到 cc-monitor 已有的三个基础模块（见「依赖」）。

## 判定方式（每个账号一行）

向本机后端守护进程查询 `quota-read`（本机中继记下的额度记录），取每个账号的 `warm` 字段。判定在 cc-monitor 核心完成：`act` 为 `send`（发送）或 `wait`（等待），`at` 为唤醒时刻，`atText` 为唤醒时刻的可读形式，`text` 为原因说明。脚本只按 `warm` 发送和休眠。账号按「agent 类型 ＋ 账号名」匹配：两种 agent 类型下的同名账号分别判定、分别提交。核心的判定如下：

| 账号当前状态 | 动作 |
|---|---|
| 5h 窗口正在计时（重置时刻在将来） | 不动作，在重置时刻 ＋ 60 秒唤醒 |
| 5h 窗口已过重置时刻且之后无读数，或本机近 7 天从未采到该账号的用量 | 用该账号发送一条消息，使窗口开始计时 |
| 已发送过一条，重新读取后仍无窗口 | 不再发送，等该读数满 7 天后再发送一次 |
| 读数里只有 7d 窗口，没有 5h 窗口 | 不发送 |
| 请求被拒（5h 或 7d 已用满），或 7d 用量已达 100% | 等到对应窗口重置 ＋ 60 秒 |
| 需要登录，或按量计费账号缺少 API key | 记录一行，1 小时后再检查；令牌续期暂时失败且带有重试时刻的，等到该时刻 ＋ 60 秒 |
| 账号 0 的令牌即将过期或已过期，且不由 cc-monitor 续期（由该 agent 自行续期） | 不发送，1 小时后再检查 |
| 正在使用超额额度 | 不发送；等到受限窗口重置 ＋ 60 秒，无法确定重置时刻时 1 小时后再检查 |
| 按量计费账号（无额度上限） | 不发送，1 小时后再检查 |
| 额度记录无法解析（不是 JSON，或读取失败） | 所有账号都不发送，15 分钟后再检查；说明中写明是哪个文件无法解析及原因 |
| 账号库中没有该账号 | 跳过 |

发送后重新读取 `quota-read`：该账号的 `warm` 变为等待（窗口已开始计时）⇒ 成功，在其 `at` 唤醒；仍为发送、报错或超时（后端单次发送上限 120 秒）⇒ 记为未成功，15 分钟后重试。读取额度记录失败 ⇒ 15 分钟后重试。脚本不自行计算时刻，唤醒时刻与可读时刻都照抄 `warm`。

**注意：未采到用量 ＝ 状态未知，不等于窗口未在计时。** 额度记录只包含经过本机中继的响应；该账号在别处使用（其他机器、未经中继的 claude）时，本机无从得知。要确认只能发送一条消息，而**正在计时的窗口不会因此被推后**（实测：窗口已在计时时，响应给出的重置时刻与原来相同），所以「未采到就发送」没有代价。发送后读回的就是事实，之后按事实判定；读回后仍无法确定的账号不会反复发送。

**读取重置时刻无需发送请求。** 中继经手的每个响应都会记入额度记录，随时可以用 `quota-read` 读取。需要发送的只有一种情况：让一个**未在计时**的窗口开始计时。中继从未见过的账号，其当前状态只有两种途径可知：发送一条消息，或实际使用一次。

## 发送方式

发送逻辑只在 cc-monitor 后端一处实现（轮换每次决策后按事实挑出需要开窗的账号时，后端也调用这里）：帧命令 `quota-warm`，只由后端守护进程响应（「同一账号 15 分钟内只成功发送一次，失败的不计」这一记录只保存在守护进程中）。脚本通过 `ccm -- --resident-call --stdin-line --within-ms <毫秒>` 调用它，stdin 传一行 `{"cmd": "quota-warm", "args": {"agent": "<agent 类型>", "account": "<账号>"}}`；读取额度记录也用同一方式（`{"cmd": "quota-read", "args": {}}`）。守护进程未运行 ⇒ 返回 `resident_absent`，本次不发送。

响应为 `{agent, account, sent, at, resets_at, failed}`：
- `sent` 为假：守护进程中该账号 15 分钟内已成功发送过或正在发送（轮换开窗发送的也算），按那一次的结果响应。
- `resets_at`：额度记录中该账号当前的 5h 重置时刻（无读数 ⇒ `null`）。
- `failed`：本次调用之前最近一次发送失败的情况 `{at, why, raw}`（时刻、原因、原始输出）；之后成功发送过 ⇒ `null`。失败的发送不占 15 分钟的限额，也不会自动重发，再次调用即重新发送；本次调用自身失败 ⇒ 返回错误，原样带上原因。

后端按适配层登记的方式，把本程序作为 ccm 启动，运行一次 `claude -p`，经过本机中继（响应头由中继记入额度记录）：

- 使用 haiku，不提供工具，不启动 MCP，只读取项目级设置，关闭思考（`MAX_THINKING_TOKENS=0`），不发送非必要请求，不写会话记录，系统提示词替换为一句话。
- 工作目录为 `~/.cc-monitor/autostart/`：cc-monitor 后端在历史页与会话列表中隐藏工作目录为该目录的会话。
- `--no-rotation`：本次发送不加入轮换池。本机启用轮换时，不加此参数，这次发送会被分配到其他账号，预热就白做了。
- 账号由 `--account <名>` 指定；环境变量沿用后端进程的（`PATH` 替换为启动会话的 shell 的 `PATH`）。

**开销**（实测一次，claude 2.1.289）：系统提示词替换为一句话后，输入约 870 token（claude 自带、无法去除的部分），输出 4 token。不替换系统提示词约 6.8k token：缓存命中时按一成价格计费，但每隔几小时才发送一次时缓存早已过期，要按写缓存价格计费，因此替换更省。

## 用法

```text
scripts/quota-warm status      只读：每个账号一行，需要发送的标「⇒ 需要发送」
scripts/quota-warm once        运行一次（需要发送的发送）后退出
scripts/quota-warm run         先运行一次，之后按最早的唤醒时刻自动唤醒再运行，持续运行
```

| 选项 | 默认值 | 说明 |
|---|---|---|
| `--accounts work,personal` | 额度记录的候选账号（`quota-read` 的 `candidates`：有过读数的账号 ＋ 账号库中尚无读数的账号） | 要检查的账号（逗号分隔，填账号库中的名字） |
| `--dry-run` | 关 | 只判定、不发送（该行写「需要发送（--dry-run，未发送）」） |

- `once` / `run` 持有锁文件 `$XDG_RUNTIME_DIR/quota-warm.lock`（该目录不存在 ⇒ `/tmp/quota-warm-<uid>.lock`，内容为 pid）：同一时刻只运行一个实例，第二个实例直接退出并给出锁文件位置。`status` 不加锁。不向 `~/.cc-monitor` 写入任何内容。
- `run` 的长时间休眠分段进行（每段最多 10 分钟），每次醒来按实际时刻重新计算，机器休眠后恢复不会睡过头；两次运行至少间隔 30 秒。没有需要检查的账号 ⇒ 退出。
- 需要常驻运行时，自行选择方式启动 `run`（tmux 窗口、用户级服务等）；需要保留日志时，自行把 stdout 重定向到文件。cc-monitor 不代为安装。

## 输出格式

`status` 每行为 `<agent 类型>/<账号>  <说明>`：说明取自 `warm.text`（核心按上面的判定表写好的一句，重置时刻也写在其中，按本机本地时间），脚本不另行编写；需要发送的行末尾加「⇒ 需要发送」。额度记录无法解析 ⇒ 每个账号的行都是同一句：哪个文件无法解析、原因是什么，不发送。

`once` / `run` 只输出到 stdout，每行一件事：

```text
开始（run）：额度记录的候选账号
claude/work: <warm.text>
claude/personal: <warm.text> ⇒ 已发送
claude/team: <warm.text> ⇒ <后端返回的错误，原样>
claude/personal: <发送后重新读取的 warm.text>
claude/team: 仍未开始计时 ⇒ 未成功，15 分钟后重试
下次 12:29
```

未成功的常见原因：本机后端守护进程未运行（`resident_absent`）；响应未经过中继，额度记录没有新读数；账号需要重新登录；ccm 无法启动 claude（见 `failed` 的说明与原始输出）；超时。

## 依赖（cc-monitor 的基础模块）

- 向本机后端守护进程发送帧命令（`--resident-call`）：读取额度记录与开窗都通过它调用。
- 本机的额度记录（`quota-read`）：未指定 `--accounts` 时，账号列表也取自这里（`candidates`），脚本不另行扫描账号库。
- 后端守护进程用指定账号发送一条消息（`quota-warm`）：经 ccm `--account <名>` 启动一次 `claude -p`，经过本机中继；`--no-rotation` 使这次发送不参与轮换。
- 后端隐藏工作目录为 `~/.cc-monitor/autostart/` 的会话（历史页、会话列表、流上的会话通告）。

## 额度、账号与切换账号：后端命令

调用方式、五种写入语义与失败的读法见入口 skill `ccm`。编写轮换策略（轮换按什么规律切换账号）另见 `ccm-rotation`。

- 各账号的剩余额度与重置时刻：`quota-read`（本机中继记下的额度记录，每个账号带有格式化好的若干行 `rows` 与开窗判定 `warm`）。读取从不发送请求。
- 实时探测一个账号：`quota-probe {agent, account}` 会用该账号实际发送一次请求，属于操作，不应当作读取使用。开窗只用 `quota-warm`（仅在流上可用）。
- 某个会话当前使用哪个账号、轮换如何排序：`rotation-view {target: {sid}}`（查看一份策略写 `{strategy}`，查看本机某种 agent 类型的轮换池写 `{pool}`）；每个账号当前的状态：`rotation-facts`。
- 立即切换账号：`rotation-use-now {sid, account}`（幂等，可安全重试；会话不重启）。
- 账号登录状态：`login-status {account}`；在终端里登录用的命令：`accounts-login-cmd`；退出一个账号的登录：`login-out`。
- 账号库：`accounts-list {agent}` 列出账号（仅在流上可用）；`accounts-verify` 校验；`accounts-repair` 修复（幂等）；`accounts-add`、`accounts-remove`、`accounts-set-default`、`accounts-init`、`accounts-rollback` 会修改账号库，修改前先与用户确认。

额度记录要给人看时加 `--text`；响应中的时刻按本机时钟书写（读者在其他机器上 ⇒ 加 `--tz <IANA 时区名>`）。

<!-- 命令：resident-call（生成物：照 `ccm -- --commands` 现打，勿手改；重打见 `tests/backend/stream/catalog_tests.rs`） -->
- `ccm -- --resident-call` `[--stdin-line] --within-ms <毫秒> [--tz <IANA 名>]`：向本机的后台服务发送一条帧命令（stdin 一行 `{cmd, args}`）：连接套接字、握手（关注列表为空）、发送请求、等待对应的响应，向 stdout 输出一行响应，退出码 0；后台服务返回失败时向 stderr 输出一行其失败信封，退出码 2；无服务监听时返回 `resident_absent`（不启动临时进程替代）；`--within-ms` 必填（等待时长由发起方决定，缺少时返回 `bad_args`），超时未响应时返回 `timed_out`
<!-- /命令 -->

<!-- 命令卡片（生成物：由登记处的去处表 `AUDIENCE` 与登记行生成，勿手改；重新生成见 `tests/backend/stream/skill_map_tests.rs`） -->
- `quota-read` · 只读：本机的额度记录。无参数。`--view` 可选：`quota_read`
- `quota-probe` · 动作：用指定账号查询一次额度。请求参数 `{ agent: string, account: string }`
- `quota-warm` · 动作 · 仅在流上可用：激活一个账号的额度窗口。请求参数 `{ agent: string, account: string }`
- `rotation-facts` · 只读：每个账号当前的状态信息。请求参数 `{ agent?: string }`
- `rotation-view` · 只读：一个会话 · 一份策略 · 本机某类 agent 账号池当前的轮换状态。请求参数 `{ target: ({ sid: string } | { strategy: string } | { pool: string | null }), hours?: number, limit?: number, sawChanged?: boolean }`。`--view` 可选：`rotation_view`
- `rotation-use-now` · 幂等：立即使用该账号。请求参数 `{ sid: string, account: string }`
- `accounts-list` · 只读 · 仅在流上可用：账号清单。请求参数 `{ agent: string }`
- `accounts-init` · 动作：新建账号库。请求参数 `{ name: string, dryRun?: boolean }`
- `accounts-add` · 动作：新建一个账号。请求参数 `{ name: string, kind: ("subscription" | "api-key"), credFile?: string, baseUrl?: string, key?: string, isDefault?: boolean, dryRun?: boolean, agent?: string, authStyle?: ("bearer" | "x-api-key" | "none"), models?: { main?: string, small?: string, subagent?: string } }`
- `accounts-remove` · 幂等：删除一个账号。请求参数 `{ name: string, force?: boolean, dryRun?: boolean }`
- `accounts-set-default` · 幂等：设置默认账号。请求参数 `{ name: string, dryRun?: boolean }`
- `accounts-repair` · 幂等：修复账号库（幂等）。请求参数 `{ dryRun?: boolean }`
- `accounts-rollback` · 条件写入（`backup`）：按一份备份还原。请求参数 `{ backup: string, dryRun?: boolean }`
- `accounts-verify` · 只读：校验账号库。无参数
- `accounts-login-cmd` · 只读：在终端中登录一个账号的命令行。请求参数 `{ name: string, dryRun?: boolean }`
- `login-out` · 幂等：退出一个账号的登录（运行该 agent 声明的退出命令）。请求参数 `{ agent?: string, account: string }`
- `login-status` · 只读：查询一个账号是否已登录（运行该 agent 声明的状态命令）。请求参数 `{ agent?: string, account: string }`
<!-- /命令卡片 -->
