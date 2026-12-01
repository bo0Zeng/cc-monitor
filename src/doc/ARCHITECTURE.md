# 架构总览

cc-monitor 是 AI 编程 agent（Claude Code · Codex）会话的**观察者和启动器**：agent 跑在用户自己的终端里，cc-monitor 读它写下的会话记录来显示，替用户起会话、管机器，不接管 agent 本身。

本篇回答：由哪几个进程组成、一件事住在哪一层、各子系统谁调谁、为什么这么分。只写现在是什么样。新贡献者先读这一篇。

相关文档：

- 全局不变量 → [INVARIANTS.md](INVARIANTS.md)
- 帧协议、一次性命令与跨进程文件 → [IPC-PROTOCOL.md](IPC-PROTOCOL.md)（总述）· [IPC-COMMANDS.md](IPC-COMMANDS.md)（协议级的那些）＋ `src/shared/ccm/<功能>.md`（各功能的命令逐格），都从代码生成
- 加东西 / 撤东西的做法 → [CONTRIBUTING.md](CONTRIBUTING.md)
- 逐文件清单 → 界面 [`src/README.md`](../README.md) · 壳 [`src/frontend/shell/README.md`](../frontend/shell/README.md) · 后端 [`src/backend/README.md`](../backend/README.md) · 手机 [`src/mobile/README.md`](../mobile/README.md)

---

## 0. 一个核心，两层适配

```
 输入适配层（每家 agent 一个）       核心（后端，一处）                    输出适配层（每个出口一个）
 claudecode · codex · fake    ──▶  通用会话 / 记录模型              ──▶  桌面界面：帧 → 壳（只转运）→ webview（只排版）
 盘上原始格式 ⇒ 通用模型             一切判定、一切成品只算一次           壳的原生窗：文件窗口（egui，一窗一进程）
                                    成品 ＝ 值 ＋ 写好的字 ＋ 语气         手机（src/mobile）：经 SSH 连常驻后端
                                                                        CLI：ccm -- --子命令（--json / --text）
                                                                        对端后端：扇出时本机问远端
```

- **核心**＝后端（`src/backend/`）里「判定与写字」的那一处：读会话、判活、划段、挑号、渲起会话那一行、写用户文件、出每件成品的全部格。
- **输入适配层**＝`src/backend/agents/<家>/`：把那一家的盘上格式翻成通用模型（`cmd_wire::sessions::record::Record` · 会话活动 · 步骤结果的数），申报那一家用了哪些文件；只给码 ＋ 原话，句子由核心写。
- **输出适配层**＝每个出口：挑格、按核心算好的格筛 / 排、按预算截、装运。不判定、不写句子、不按码取字；不自己另写格式化：Rust 出口要格式化（时长 · 大小 · 个数 · 截字）只经 `copy-core`（§2.7），界面会走的钟只经 `duration-format.ts`（与 `copy-core` 对同一份金样，§2.9「会走的钟」），别的字由核心写好照摆。

能力全进核心，实现只一处：一个出口要改形，只要核心里已有那一格，就只改出口自己；核心里没有，就动核心一次，补给所有出口（判法见 §2.9）。

---

## 1. 进程与数据流

### 1.1 进程

| 可执行文件 | 是什么 | 谁起它 |
|---|---|---|
| `cc-monitor`（壳的包名 `monitor`） | 桌面界面进程：webview 窗口 ＋ 通信层面 A 的客户端。零 SSH，不写用户文件 | 用户 |
| `ccm`（开发树里叫 `cc-monitor-backend`） | 唯一的后端。每台机器上 `~/.cc-monitor/bin/ccm` 就是那台的后端，也是用户敲的 agent 的壳（argv 打头是 `--` 加后端词才进后端，其余交给 agent） | 本机：monitor 连上来时起；远端：monitor 接那台时经一次 exec `--resident-ensure` 起（已在跑就用那一个）；手机：同一条 exec |
| `cc-monitor-filewin` | 文件窗口，壳的第二个二进制，独立前端，一个窗口一个进程 | monitor（父子管道：通道就是窗口进程的 stdin / stdout，不监听） |
| 手机 app（`com.ccmonitor.mobile`） | Android 前端，Kotlin | 用户 |

agent 不是我们起的进程：后端渲好一行 `ccm …`，交给用户的终端去 exec（§3.5）。

```
本机                                                          远端（每台）
┌ cc-monitor（界面，零 SSH）──┐   父子管道   ┌ 文件窗口 ×N ┐
│ webview 窗口 · 通道客户端   │◀─────────────▶│ call /      │
└──────┬─────────────────────┘               │ subscribe   │
       │ 本人 Unix 套接字 / 管道              └─────────────┘
┌──────▼──────────────────────────┐  SSH（链路 · exec · SFTP）  ┌ 常驻后端（与本机同形）┐
│ 本机常驻后端                      │ ──────────────────────────▶│ ＋ 中转（进程内）      │
│ 持有到各远端的全部 SSH（含 SFTP） │                            └──────────▲────────────┘
│ 中转 ＋ 上游选择                  │ ◀── agent 经中转口连进来               │ SSH（手机自己那条）
└─────────────────────────────────┘                             ┌─────────┴────────┐
                                                                 │ 手机 app          │
                                                                 └──────────────────┘
```

- 本机固定两个进程：monitor ＋ 本机常驻后端。Linux 上后端脱离起，只听家里的本人 Unix 套接字 `<家>/run/backend.sock`（`run/` 只给本人、收连接时核对端 uid、目录独占锁；没有钥匙），monitor 接上它；monitor 关了，后端按那台机器的「退出行为」留下或退出，下次 monitor 起来接回。Windows 上后端是 monitor 监护的子进程（管道），随 monitor 退出。
- 远端每台一个常驻后端，与本机同形。本机后端在那条 SSH 连接上开一条链路，在那台跑 `ccm -- --resident-attach` 小中继去连那台的套接字、原样对拷；不另开任何口。那台后端比 monitor 旧就换一份。远端只支持 Linux（x86_64 / aarch64），别的系统连上时显式拒绝。
- 手机走同一个门：自己拨 SSH，`--resident-attach` 一条长连接（接不上先 `--resident-ensure`；那台相对这一版的新旧在 attach 回话里，§3.9）。设置页「测试连接」也走这一串（本机后端拿表单那份配置跑一趟同一个连常驻的客户端）。
- 门与载体的细则（attach 行、拒绝理由）在 [IPC-PROTOCOL.md](IPC-PROTOCOL.md) §1；为什么没有钥匙在 INVARIANTS §48.1。
- 一个常驻后端可以同时接多个客户（桌面 · 手机 · 小中继），连接数归零那一刻按「退出行为」当场决定退不退。

### 1.2 会话内容流：本机与远端同一条帧路

```
   <agent 家>/projects/<编码后的 cwd>/<sid>.jsonl        （agent 写）
                 │  那台后端的 observe/watcher 盯文件，逐行出 line 帧
                 ▼
   本机：本人套接字 / 管道  ·  远端：本机后端持有的那条 SSH 长连接上的链路
                 ▼
   monitor stream_source/batch.rs 的 LineIntake：攒批 · 静默窗 · 续点
   （本机那条经 local_lines.rs 进同一个收口）
                 ▼
   event_replay.rs：重放缓冲（每个会话只留尾巴）· 大小分流 · 就绪点
                 ▼  通道订阅 session-lines，按 credit 交格（窗口作用域事件 chan-items）
   界面 events.ts → tabs.ts（TabManager）→ render-stream-record.ts
                → record-timeline.ts（按 seq 插入）→ stream.ts → render.ts → DOM
```

- **同一个收口**：壳只读本机后端那一条；远端那台后端的 `line` 帧沿 SSH 长连接回到本机后端，由它原样包成 `relayed` 转来（`control/feeds.rs`），与本机的帧进同一个收口 `stream_source/batch.rs` 的 `LineIntake`。换的是源，不是管线。
- **流只发要看的会话**：每台一张名单台（`resident-client` 的 `watch::Desk`）：attach 行带上「在看哪几个会话」、那台从第一帧起照它发，之后变了经 `stream-watch {sids}` 报；刚进名单的会话从第几行起上流由那台回，界面据它补上没上流的那段。名单从空开始；桌面名单 ＝ 主窗口在看的 tab ∪ 有 `session-lines/<sid>` 订阅的会话（壳 `stream_watch.rs` 交名单台），手机是它屏上的会话（手机核心 `src/mobile/core-rs/rust/resident.rs` 计数）。
- **seq 是后端给的行号**，界面 `RecordTimeline` 按 seq 二分插入，后端交格的先后不影响画面。一条记录至多一张卡：纯工具的记录画成一张「几步」卡（每步一行），界面不把相邻的并组 —— 哪几条收进「过程」只由后端划段（`observe/recognize/turns.rs`）。
- **起停与状态也在这条流里**：会话账本整本在后端（`observe/session_ledger`），帧 `session_added` · `session_left` · `sessions_replayed` 随 `session-lines` 一起来，起停帧没 credit 也照交（照扣，可欠）、不许丢。monitor 只留一份「那台说过的成品」缓存（`session_book.rs`；每台一本，成品由本机后端折好交来，壳不折；手机那一侧见 [src/mobile/README.md](../mobile/README.md)「模块」）。到那台的连接断了，由本机后端给那台活的 · 可重连的每一条发一帧 `session_left`（「说不清」那张脸，`control/feeds.rs`）；monitor 不合成，只把那台「清单报完了」作废。
- **背压**：界面给 credit；实时行没有 credit 就丢，并在原位报 gap，界面按行号向那台后端补（帧命令 `history-lines`）。
- **大小分流**（`event_replay.rs::on_line_batch_awaited`）：小批逐行一格；大批（`--resume` 灌历史、重放）按 `CHUNK_SIZE = 600` 切块、末块先发，每块带 batch 边界，界面进 batch 模式（代码高亮延后）。
- **启动序**：主窗口先经通道订好每台机器的会话流，再发 `frontend-ready`（带优先会话）——那就是这些订阅的就绪点。monitor 在 `event_replay.rs::ready_point` 里按会话分组切块、优先会话先交；起停的成品在同一条流里原位交（骨架在行前、终局在行后，`session_book.rs` 的 `Book::replay`），没 credit 也照交，就绪点前后不另发事件。本机活会话的骨架 tab 也由这条流的起停帧给出。
- **冷读也问那台后端**：历史清单、整页正文、按偏移读、按行号读、子 agent、全文搜索都是帧命令（`history-*`）。记录解释（一行 jsonl → 通用记录，各家的翻译表在 `agents/<家>/`）只在后端，界面按 `t` 与格排版；主线外清单（ESC 回退掉的那几条）也是后端给的成品（实时帧 `session_branch` · 冷读 `history-branch`）；多台的搜索结果由本机后端合并排序。
- **「X 变了 ⇒ 重读」只一种帧** `changed {topic, key?, rev?, body?}`：主题表（名字 · 可不可丢 · 带不带小成品、上限）只住后端 `wire/topic.rs`，协议见 IPC-PROTOCOL「`changed` 主题表」。壳不认主题，按 `topic` 原样扇给订了 `changed/<topic>` 的界面订阅；界面按生成的 `Topic` 订、读，带了 `body` 就不重问。
- **Task 面板**：那台后端盯 `<agent 家>/tasks/`，一批事件按 sid 去重发 `changed {tasks, key: sid}`，界面订 `changed/tasks`，收到就重问 `tasks-list`。

### 1.3 每条线的源头

按「源头是谁」切，是不会切错的那种切法：

| 线 | 源头 |
|---|---|
| 会话内容 · 历史 | `<agent 家>/projects/**/*.jsonl`（冷读与实时读同一份；Codex 是它自己的 rollout 文件，由适配层申报） |
| 判活 | `<agent 家>/sessions/<PID>.json` ＋ tmux 会话上的 `@ccm_sid` |
| 用量 | 中转经手的回包头 ＋ 官方客户端报的用量（`quota-probe`），都记进额度账 |
| 起会话 · 控制 | 用户意图 |
| 窗口绑定 · 拉前 | 点 ↗ 那一刻现查一串进程：本机从 agent 进程往上；远端从此刻连着那个会话的终端（那台报出它的 `SSH_CONNECTION`，本机后端在连接表里认出这台电脑上开着那条连接的进程链）。每一级「显示在哪个窗口」：Windows 问它的控制台；Linux 问 bash / zsh 接入块认下的那一份 |
| 账号 · 上游 | `~/.cc-monitor/accounts/accounts.json` ＋ 每台机器一份 API 号凭据表 |
| 配置 | 各自的配置文件（monitor 的 `config.json` · 每台后端的 `backend.json`） |

### 1.4 界面对后端只有两个动作

```
call(origin, op, payload)  → 一次性请求
subscribe(origin, kind)    → 流
```

- `origin` 是唯一寻址键，本机也有值（`<local>`）。判定只住 `src/frontend/ui/ipc/origin.ts`，别处一律 `isLocalOrigin` / `isRemoteOrigin`。
- webview 那一侧的通道客户端是 `chan.ts`（通信层面 A 成员）；握手时那台在 hello 里交出它接受的命令（`commands`）与这台做不到的（`unavailable`），做不到的命令界面事前置灰。
- Tauri 命令只剩「monitor 自己的事」：窗口 · 拉前 · 本机 monitor 配置 · 日志与数据位置 · 重放缓冲 · 本机后端起停与引导 · 通道本身 · 放字节 · 足迹里 monitor 自己的事实。它们逐条登记在 `parity_ledger` 的 `LEDGER`，实现碰到后端的由 `command_home_registry` 判红（加一条的步骤只在 [CONTRIBUTING.md](CONTRIBUTING.md) §2.2）；全仓只有 `src/frontend/ui/ipc/commands.ts` 直接调 `invoke`。

---

## 2. 层边界

### 2.1 三层

- **前端**：把后端给的东西排版成像素、收手势，并在用户面前开终端窗口。不做判定、不拼命令串、不缓存业务数据。桌面界面状态只有一份 pub-sub：`app-store.ts` 的 `Slice`（当前机器 · 账号快照 · 当前 tab），tab 那一层是 `tab-store.ts` ＋ `tab-router.ts`，overlay 视图的开关收在 `overlay-router.ts`。
- **通信层**：`src/comms/` 下五个包，分两种。
  - **搬字节三包**：面 A 通道 `comms-inward`（前端 ↔ 各处后端，按 `origin` 寻址）· 面 B 中转 `comms-outward`（agent ↔ 上游 API，按路径前缀寻址）· 出网口 `egress`（这台所有出站 TCP 只在这里开，按一份出网描述直连或经代理：HTTP CONNECT · SOCKS5；中转的宿主 `relay/` 把它交进中转，拨号核心直接链它）。零判定、不自己写句子，只有一种例外：通道写自己没成的那一句。
  - **拨号端核心两件**：连常驻后端的客户端 `resident-client`（桌面 · 手机核心 · 后端都链它；收尾怎么判、那几句话归它）与拨号核心 `ssh-dial`（判定之家：竞速 · 跳板 · 主机钥匙判定 · 鉴权 · 保活 · 按身份复用 · 开 channel 之后的几种用法 · SFTP 客户端；手机 `mobcore` 链同一份，后端的 `dial/` 在它上面）。
  - 五包都不读盘、不起进程、不绑端口：凭据与端口由宿主交进来（钥匙由宿主读好 PEM 文本交进 `ssh-dial` 的 `env::key_from_pem`，端口转发的本机口由宿主绑好交进 `uses::run_forward`）。`egress` · `ssh-dial` 是后端那棵 workspace 的成员，另三包是壳那棵的（§2.7）。
  - 边界判据（`tests/common/guard-core/rules/comm_boundary_registry.rs`，头注写着各条管什么）管搬字节三包 ＋ `resident-client`；`ssh-dial` 不进。
- **后端**：其余一切干活的——读会话、起进程、动 tmux、拨 SSH、管资产、管账号、写用户的文件。

### 2.2 后端：一份代码、两种承载

后端是一份代码、两种承载：本机常驻后端与每台远端的后端是同一个二进制，本机与远端的唯一差别是通道（管道 / SSH）。本机就是不走 ssh 的远端。

进后端的口有两个、平级，分派都住 `stream/`、共用一张命令表：帧面（monitor · 手机 · 外部前端经通信层面 A 走这条）与 CLI 面（`main.rs` 交给 `stream/cli.rs` 的一次性分派，用户与脚本敲 `ccm` 走这条；帧命令派生出同名的 CLI 子命令，§3.2）。

**分层**：后端各层是各自的包，只往下引（`platform/` 最底、谁也不引；引了上层就编不过），每层引哪几层只以它自己 `Cargo.toml` 的依赖表为准（编译器管着）；包根头注里还写着的引哪几层的名单不作数。整包归一个插件的层不再细分；多插件的层（`control/` · `faces/`）里按插件分文件夹（§2.10）。登记处只一个：后端那一份就是插件清单（§2.11）。

**几样事各只一口**（`src/backend/clippy.toml` 的禁用名单，deny；放行写在调用点并写理由）：

| 事 | 唯一的口 |
|---|---|
| 碰盘 · 写句柄 · 跨进程锁 | `platform/fs/`（读 `Ro`，写拿 `Face` · `NewFile` · `Own`，INVARIANTS §41.6）· `platform::lock::hold` |
| 起子进程 | `platform/child.rs`（经宿主口起 tmux 是 `host::tmux::child`） |
| 出站 TCP | 出网口 `src/comms/egress`（`egress::open`） |
| 取此刻 | `common::time::now`（及 `now_secs` · `now_ms`） |

模块地图（`src/backend/`，逐文件清单见它的 README，每个目录的 `mod.rs` 头注是那一块的说明）：

- `platform/`：平台原语与平台 cfg 的唯一住处（独立 crate `backend-platform`，不引后端里任何别的层；路径 · 进程 · 判活的读法 · 信号 · 文件原语 · 脱离）；`platform/shell/` 是 shell 方言知识的唯一住处（引号 · 定义函数 · 导出环境 · rc / `$PROFILE` 在哪）。
- `host/`：宿主口（终端住在哪种宿主里：tmux · 托管）（独立 crate `backend-host`）。`host/tmux.rs` 是起 `tmux` 进程的唯一一处（`child`：别处对 tmux 下命令经它拿命令、argv 自给）与终端名单 · 会话快照探测器 · 观测那两跳 `sh -c`；`host/managed.rs` 是托管那一臂；`host::list` 把两种宿主的行合成一份。`wire/ccm_line/`：`ccm` 这一行的词与解析（旗标 · 默认值 · 自己叫什么 · 配置那一段的记号）；起会话 · 账号域 · 别名那一族都引它，做事那一半住 `control/sessions/launch/ccm/`。`control/` 与 `observe/` 都引它，它引不到那两层（包的依赖管着）；「真起 tmux 的生产文件恰好是 `host/tmux.rs`」由 `target_parity_guard` 判。
- `observe/`：产出观测帧的读（会话文件 watcher · 会话账本 · 划段 · tmux 观测 · 历史 / 搜索 / 任务 / 账号查询）。
- `control/`：改状态的动作，以及只喂控制决策的只读查询（起会话与命令渲染 · kill · 送键 · 抓屏 · 分叉落盘 · 常驻与退出行为 · 部署计划 · 写用户文件的那一族 · 两台之间复制 `transfer-copy`）。
- `files/`：文件管理的读面（常驻文件名索引 · 列 · 读 · 按内容搜）。
- `accounts/`：账号域。账号库管理（`manage/`）· 登录令牌（`oauth/`）· 额度账（`quota/`）· 轮换（`rotation/`）· 上游选择（`relay/`，模块 `relay`：这一发走哪个上游、注入什么凭据、钉在哪个号）。
- `agents/`：用户的 AI CLI 的适配面（claudecode · codex · 测试用的 fake），一家一行注册表，含记录解释与用量读法。
- `plugin/`：调外部程序的口（找 · 问 · 起 · 收）；经它起的是计划读面的 `pb` 与独立进程插件（§2.11）。
- `relay/`：中转的宿主（门 · 监听 · 根钥匙）；中转本体是通信层面 B。
- `dial/`：SSH（连接池 · 链路 · SFTP · 问远端后端 · `~/.ssh/config` 解读 · 端口转发 · 开终端那一行）。
- `deploy/`：装 / 升级远端后端的判定与编排（独立 crate，桌面后端答 `deploy-plan` 与手机 `mobcore` 同一份）：那台要哪一格 · 落点那一份是谁 · 只升不降 · 残件 · 常驻那一份旧不旧。
- `test-meters/`：测试档的量具（独立 crate，只在各包的 dev 侧）：线程级内存量具 · 金样比对 · 听 `tracing` 说了什么；体住 `tests/backend/`。
- `text-guards/`：守卫包（独立 crate `backend-text-guards`，只在 dev 侧链 `guard-core` 与测试沙箱，不引后端任何一层）：只读源码文本的扫描型守卫挂在这里，改一份文档不用编整棵后端；体住 `tests/backend/`。
- `assets/`：skill / MCP / 别名的计算、判定与写，资产目录与同步，两台之间的装由本机后端当枢纽。
- `history/`：历史跨机 join 与注解（星标 / 改名 / 隐藏 / 在哪几组 / 固定）与组（§3.10）；会话血缘（谁起的谁，`history/lineage.rs`）也住这里（独立的包 `backend-history`）。
- `plan/`：计划页的读面（这台机器上的计划工作区、每片的图与状态）。
- `screens/`：远端屏幕（屏进程与家 · 搬 RFB 字节 · 接手门 · 后端唯一的 RFB 客户端：看 · 动 · 等）。
- `faces/`：帧面宿主，每条帧命令的处理器：读入参、调本体（`observe/` / `control/` / `accounts/` …）、把结果写成成品（写好的字 · 语气多在这里照文案表写），是核心出成品的那一处（§2.9）；按功能分文件夹的多功能包（§2.10）；格目录与通用投影住根上，是公共。
- `wire/`：帧面的协议零件（帧定义 · typed 命令 · 登记形状 · 复制详情 · 码 → 句 · 主题表 · 监听判定 · 收场闸 · CLI 面读入参 · `--text` 拼字 · 出口写钟面），各功能都引它。
- `stream/`：进后端的口，最上面那一层（命令表 · 帧面的信封与分派 · CLI 面的分派 · 对后端其余部分开的门 · 总期限 · 出口声明 · tee 消费侧与活卡），是公共：功能只经登记处 `stream/inbound/registry/` 挂上来，`stream/` 里还点名功能的那几份是欠账（§2.10）；除 `main.rs` / `lib.rs` 谁都不引它（它住主 crate，拆出去的那些包够不着）。本机后端问别台：转界面带 `machine` 的那一问与本机后端自己的有类型那一问走那台的常驻流（`control/feeds.rs` 的 `forward` · `call`），其余经 `dial/remote_ask.rs` 的 `--resident-call`。
- `footprint/`：足迹（这台机器上 cc-monitor 写过什么、能不能撤）；`common/`：两个以上的层都要、平台无关、不认业务概念的纯工具，碰盘只经 `platform::fs`（三条门槛写在 `common/mod.rs` 头注；成品格的标记类型 `cells` 也住这里），眼下还住着几份带业务概念、待搬回主人包的（如 `machine_prefs` · `batch_book` · `session_snapshot`；`attachment_dir` 只剩一份过渡转发，调它的两处跟上就删）；`stderr_log/`：脱离起的常驻后端把 stderr 落进一份有上限、滚动的文件（设置页「日志」里看得到）。

后端分两块、零互相依赖：**原生后端**（会话 · tmux · 账号 · SSH 与两台之间的传输 · 资产 · 历史 · 中转宿主）与**文件管理后端**（只管本机的读和写：列 · 读 · 搜 · 写用户的文件 · 上传块 · 解压 · 提交，即 `files/`：读族 ＋ `write.rs` · `upload_chunks.rs` · `extract.rs` · `commit.rs` · `batch.rs`），两块只共用 `platform/` · `common/`；原生那一块够到文件管理那一块只经 files 那个功能的帧面里那三扇门（`faces/files/files_*_face.rs`）。两台之间复制 `transfer-copy`（`control/files/transfer_copy.rs`，SFTP 腿 `control/files/transfer.rs`）归原生那一块（拨号拿会话、搬字节），它要的路径解析 · 暂存件命名 · 摘要住 `common/`。文件管理那一块是独立的包 `backend-files`：只依赖纯工具与平台两层由它的 `Cargo.toml` 管，上层够得到的只有它的 `pub` 项（谁读哪一项由 `pub_reader_registry` 数着）。

### 2.3 `observe/` 与 `control/`：按用途分，不按读写分

- 任何改状态的 tmux 命令（`set-hook` · `set-option` · `new-session` · `kill` · `send-keys`）归 `control/`。
- 只喂控制决策的只读查询也归 `control/`（例：`control/sessions/terminals/gate.rs` 探 `@ccm_sid`，它不产观测帧）。
- 只有产出观测帧的读才归 `observe/`。

两层互不引用：`control/` 与 `observe/` 谁都不引用谁（两个包谁都没把对方列进依赖，引了编不过；控制侧要的观测事实由帧面宿主拼好交进去，观测侧要用控制侧的东西，由进程入口 `stream/entry.rs` 经 `Reactions` 交进来，如打标的 `tag`）。按读写分的话，那次 `@ccm_sid` 探测会被判给 `observe/`，而它唯一的调用方在 `control/`，平白造出一条反向边。

两边共用的那一层是 `history/`：活会话表（`live_table`）· 需手动那一声（`needs_changed`）· 会话输入队（`session_queue`）都住它，`observe/` 与 `control/` 都引这几样、它不引两边。它就是两层之间的共享中间层，不另开包。

### 2.4 monitor：宿主 ＋ 通信层

monitor 的 Rust 半是 Tauri 壳（`src/frontend/shell/`），只留宿主知识（窗口 · 起子进程 · 开终端 · 放字节 · 本机后端起停）与通信层；读会话、判定、改世界都在后端。壳里调后端的客户端那一组生产段零平台原语、零宿主耦合，由 `platform_home_guard.rs::platform_forms_live_only_at_home` 钉着。

壳里没有后端那几层的副本：

- 不产观测帧，读都问后端（本机那几问也走 `<local>` 长连接）；
- 调后端控制面只经通信层那一个分流器 `src/comms/inward/backend_route.rs`（失败怎么分层、各交什么码只写在它的头注里，分界是能不能证明这条命令根本没发出去；被门拒绝不另找一条路）；
- 与后端共用的只放在共享 crate `src/common/` 里；
- 壳自己的 `platform/` 住壳要的平台原语：文件原语（不覆盖改名 · 置可执行位 · 只给本人的目录）、控制台输出的解码（Windows 按那台的 OEM 代码页）、窗口与单实例。

Tauri State 都在 `lib.rs` 的 `setup()` 里 `app.manage`；漏一次 `cargo check` 抓不住、运行时第一次调用才 panic。规矩与找全消费者的做法见 INVARIANTS §8 · [CONTRIBUTING.md § 3.1](CONTRIBUTING.md)。

### 2.5 `platform/`：判据是跨 target 编译

`platform/` 是唯一允许平台原语与平台 cfg 的地方。判据不是「cfg 出现在哪」，是跨 target 编译：后端 CI 跑 `cargo check --all-targets --target x86_64-pc-windows-msvc`，本地门禁有几格在 Linux 上对 Windows target 编一遍（哪几格见 `tests/scripts/gate.sh` 头注）；`tests/backend/platform/cfgless_guard.rs` 补它的盲区（不带 cfg 的平台代码）。

「怎么读到这个事实」下沉 `platform/`（Linux 读 `/proc`，Windows 读 Win32），「什么叫同一个活进程」留通用层、两平台共用一张判定（`liveness::is_same_live_process`）。连规则也下沉，就成了每个平台一套规则。

### 2.6 零轮询：一律事件驱动，四道挡

零轮询由四道挡覆盖，口径是「每一处周期唤醒都说清事件源在哪、谁退役它」：

| 哪一道 | 管哪一块 |
|---|---|
| `src/backend/clippy.toml` 的禁用名单 ＋ `no_timer_guard`（后端） | 后端里不许有节拍。主挡是 clippy：会自己醒的构件用一处就在那一处 `expect` 写理由（期限 · 有界等待就地放行；到点要判一件事、那一刻又没有事件来的，也在那一处写清，并逐处登在 `no_timer_guard` 的 `SELF_WAKE`，§2.13）；`no_timer_guard` 管 clippy 看不见的那几格与措辞。两样各管什么只写在 `tests/backend/no_timer_guard.rs` 头注里 |
| `polling_registry` | 界面 TS 与 `src/shared/` 下的 shell |
| `src/frontend/clippy.toml` 定时器那一组 | monitor Rust 里的 `sleep` / `recv_timeout` / `interval`：用一处就在那一处 `expect` 写理由 |
| `polling_registry` 的 shell 形唤醒那一条 | monitor Rust 拼出来的 shell 循环（前三道都看不见它）：零命中，带一条合成的正控 |

后端也不产出自带节拍的 shell 串（`no_timer_guard` 的 `f09_external_beat` 零命中）。期限一律由发起那件事的一方给一个绝对时刻，下游只收紧（发起方没带期限时，转问别台那一处有个兜底上限，`control/feeds.rs`）。

### 2.7 共享 crate 与 workspace

`src/common/` 住几侧共同 link 的共享 crate，每个恰归一类、写清理由（`tests/frontend/shell/contract_crate_guard_tests.rs` 的 `CRATES`，与目录两向相等）：

| 类 | 谁链 | 放什么 |
|---|---|---|
| 契约 | 两个核心与各出口都可链；它自己只链契约 | 线上类型与它的纯编解码（cmd-wire）· 常量与家的布局（relay-route-core · deploy-contract · filewin-contract）· 按键取文案表的那一句，连带出口也照它写的格式化：大小 · 时长 · 个数 · 截字（copy-core；表的编译期内嵌在 copy-table，只叶子链；过渡期 copy-core 里还内嵌一份，§3.6）· 机制原语：锁 · 原子写 · 有上限读 · 引号 · Win32 路径形 · 等进程退出，只回系统原话与结构化结局（platform-core · cap-core · shell-quote-core · win-path-core · own-chan · pidwatch-core · 收场的 life-core，§2.13） |
| 核心库 | 只两个核心链：每台的后端（桌面这一侧的拨号端核心也在本机后端里）· 手机嵌的核心 `core-rs`；它自己只链契约与核心库 | 判定 · 汇总 · 写句子 · 格式化：face-core · batch-core · pick-core · chunk-core · creds-core · plain-path-core · acct-core · md-core · upstream-url-core |
| 判据原语 | 只在 dev 侧 | 测试的家（test-home）· 源码扫描判据的原语（guard-core） |
| 前端宿主原语 | 两个前端（monitor · 文件窗口）链，后端不链；它自己只链契约与前端宿主原语 | 两个前端只该有一份的宿主那几件（host-core · win-manifest） |

每个出口（monitor · 文件窗口）的生产闭包只许链契约 · 前端宿主原语 · 登过的通信层客户端包，一个核心库都不链（零容忍；放行哪几样只写在 `contract_crate_guard_tests.rs` 里）。类之间的依赖方向也由同一份判据钉（编译器挡不住）。部署判定住后端 `deploy` crate（`place_verdict` 在 `control/machines/deploy_plan.rs`）；deploy-contract 里还剩 `build_relation` · `build_order`，只后端调（`deploy` · `wire::listen` · `control::machines::resident`）；壳不比构建序，新旧照那台 attach 回话，照实记在 `CRATES` 那一行。共享常量让两侧「想不一致」得先把 import 删掉，漂移变成不可表示。

后端 crate 刻意不是壳 workspace 的成员：它要能在目标机上原生构建（发版交叉编成 musl 静态二进制）。壳的 workspace 成员是 `monitor` ＋ 共享 crate ＋ 通信层的 inward · outward · resident-client 三包 ＋ 文件窗口包，个数以 `src/frontend/shell/Cargo.toml` 现量为准；通信层的 egress · ssh-dial 与手机核心是后端那棵 workspace 的成员。

代价：在 `src/frontend/shell` 里跑 `cargo test --workspace` / `cargo fmt --all` 覆不到后端 ⇒ 测试、格式、clippy 要两处分别跑（壳的 workspace · `src/backend`），门禁的 `cargo` · `backend` 两格就是这两处。

### 2.8 其余几块

- **部署**：后端的字节随 monitor 内嵌，全仓只有壳的字节表一个取字节口，按目标机器的 (OS, arch) 选，没覆盖的格子写第一个字节前拒绝。装那一趟整趟在后端（帧命令 `deploy-install`，手机同一份 `deploy` crate）：「换不换、换成什么」只升不降，身份读字节里的戳、不跑它；SFTP 只写暂存区，落点由新传上去的那一份自己 `--place-self` 换进去。monitor 只交字节文件的路径、收进度。手机不在重连循环里自己装：那台比手上这一版旧 ⇒ 照接、说要更新，人按［安装］/［更新］才从包里那两份 Linux 后端装上去（`core-rs/rust/install.rs`）。
- **资产**：每台后端一份资产目录，本机后端按事件在各后端之间拉 / 合 / 推；装到别的机器要用户点，先看差异。
- **退出行为**：住那台机器自己的 `~/.cc-monitor/backend.json`，只有那台后端读写（`control/sessions/launch/exit_policy.rs`），决定那一刻现读。两格：`killOnExit`（最后一个客户走了那一刻当不当场退，缺省不退）与 `on`（没人连、这台在管的会话数为 0 满多久退，写法是收场核心那一份触发，缺省 `idle>=1d:exit`；常驻认的级只有 `refuse` · `exit`，§2.13）。

### 2.9 核心与适配层：成品 · 格目录

后端里「判定与写字」只有一处，叫**核心**；它两边各是一层适配（§0）。手机、CLI、桌面界面、对端后端都是出口；任何出口要改形，只要核心里已经有那一格，就只改出口自己。

| 层 | 做 | 不做 |
|---|---|---|
| 输入适配层（`agents/<家>/`） | 把那一家的盘上格式翻成通用模型（`cmd_wire::sessions::record::Record` · 会话活动 · 步骤结果的数）；申报那一家用了哪些文件 | 判定、写给人看的句子（给码 ＋ 原话，句子由核心写） |
| 核心（`observe/` · `control/` · `accounts/` … 与出成品的 `faces/`） | 一切判定；每件成品出全量格：值 ＋ 写好的字 ＋ 语气 ＋ 时刻字 | 认「是哪个出口在问」；为某一个出口加开关 |
| 输出适配层（壳 ＋ 界面 · 文件窗口 · CLI 面 · 手机端 · 扇出那一处） | 挑格（要哪几格）、按核心算好的格筛 / 排、按预算截、装运（帧 / 一行 JSON / 文本） | 判定、写句子、按码取字、自己另写格式化（Rust 出口只经 copy-core，§2.7；界面的走钟见下「会走的钟」） |

**成品约定**（每件成品都是这几种格的组合，出口不需要认业务）：

| 格 | 是什么 | Rust 类型 |
|---|---|---|
| 值 | 机器要的码、数、时刻（epoch / ISO 原样）、id | 普通类型；闭集的词是枚举的单元变体 |
| 写好的字（`text` · `…Text`） | 核心照文案表、按看的那一台的时区（信封 `tz`）写好的一句；语言眼下只取文案表的 `zh` 那一列（`copy-core` 取文那一处） | `common::cells::Words` |
| 语气（`tone` · `…Tone`） | 闭集：`plain` · `fail` · `now` · `need` · `warn`（该留意了，还没出错：上下文快满）· `busy`（后台有事在跑、不要人）· `offline`（那一端此刻够不着：画离线的灰，不算出错）；要用到再加 `ok` | `common::cells::Tone` |
| 活钟 `{dur}` | 要随时间走的那一截：`{text: "…{dur}…", from, to}`，出口用登记过的那一个读口填 | 过程行 `span` |
| `detail` · `raw` | 复制详情（只在失败时）· 原文透传（受认证约束的可选格） | — |

「这一格是值还是写好的字」由它的 Rust 类型说，不按格名猜：`blocks[].text` 是原文（值），`cost.text` 是核心写的字。界面自己的骨架字（按钮、菜单、标题、空状态）留在界面、也从文案表取；凡是描述数据或状态的字都由核心写。

**出口扫描判据**：按意思判两句——出口取的文案键只许骨架那几档（文案表 `kind` 的 title · control · action · aria · body）且不带插值；拿一个值去比码（字面的码；Kotlin 另认从线上类型那一包引进来的 `类型.值`）的分支里不许取文。扫的树照上表「输出适配层」那一行：界面 TS（`tests/frontend/ui/exit-rules.ts`，typescript 语法树）、壳与文件窗口的 Rust（`tests/frontend/filewin/exit_scan_tests.rs`）、手机 Kotlin（`src/mobile/detekt-rules` 的 detekt 规则）。存量登在欠账名单：头 `tests/frontend/ui/exit-debt.json`（说明 · roots · ceiling · 各 kind 凭什么），格按功能分在 `tests/frontend/ui/exit-debt/<功能>.json`（认不出的进 `common.json`），三门语言读各份的并，逐格恒等、只许删不许加。

**会走的钟**：核心写的时刻字是发出那一刻的字。秒级要走的那几处（过程行 `{dur}` · 「已等」）核心交起点或答出那一刻已等多久，出口从收到起按本机的钟接着走，不重问那台。时长只一个读口：桌面 TS `duration-format.ts::fmtDur`，手机 `core-rs` 的 `DurationFormat`（经 `Core` 调 `copy_core::short_duration`），对同一份金样 `short-duration.golden.json`。

#### 格目录

本篇说「成品」是核心交出的、照上面那几种格写的东西；登进格目录的那几件是 `wire/spec.rs::Product`（各功能在自己那一份 `Feature.products` 里登），`view` 投影只认它们。格目录（本体 `faces/cells_catalog.rs`，落盘一份金样 `tests/__fixtures__/cells-catalog.golden.json`）列出每件登过的成品有哪些格（路径 · `value` / `text` / `tone` · 类型），出口照金样就知道有没有那一格，不必读核心代码；`view` 投影按它认成品名与路径。它不是帧命令，整份目录只在测试档现算。目录不手写：每件成品登记一组用自己的 Rust 类型造的样本，经同一份 `Serialize` 走查出格路径。哪些成品已登记、格的路径写法、`pending`（判了要补、还没落地的格）与冻结规则，以金样与 `tests/backend/faces/cells_catalog_tests.rs` 的头注为准；冻结的格（每格带 `frozen`：`record` · `read_row` 整件，会话三帧 `session_added` · `session_status` · `session_left` 只冻手机读的那几格）不删、不改名、不换类型。

#### 出口怎么挑格：请求信封里的声明

出口在请求信封里交自己的声明 `view`（帧面那一格 · CLI 面 `--view`，同一份）：词是 `cells`（只要这几格）与 `omit`（这几格不要），路径照格目录写。
核心只一个通用投影（`faces/project.rs::project`）：声明先按格目录校验（认不出的词 · 成品 · 格 ⇒ `bad_args`，不静默放过），每条命令的应答里哪几处住着哪件成品写在它的登记行上（`.places(..)`，`wire/spec.rs::CommandSpec`），成功的应答照声明裁好再装运；各命令不自己认「要不要正文」一类的开关。
流要什么由 attach 行 / `--view` 交的声明说（`IPC-PROTOCOL.md` §2），没有流旗标。还靠开关定形的：入参 `raw`。CLI 面的 `--text`（给人看那一形）是所有命令通用的一个出法（`wire/ship_text.rs` 把核心写好的 `text` · `rows` 拼成字），不按命令写。

#### 一个出口的新需求：只改出口，还是动核心

| 问 | 是 ⇒ | 否 ⇒ |
|---|---|---|
| ① 格目录里已经有这一格（值或写好的字）？ | 下一问 | **动核心**：补这一格，对所有出口一次补齐 |
| ② 只是「要 / 不要某几格」「按已有的格筛 / 排」「换预算」「换装运」？ | **只改出口** | 下一问 |
| ③ 要的是新判定、新句子、新的跨会话 / 跨机器汇总、新的推送时机？ | **动核心**：新判定进核心、新格进目录；之后同类需求回到 ② | — |

格已有 ⇒ 只改出口；格没有或要新判定 ⇒ 动核心一次，补给所有出口。出口永远不自己算一格。动核心的每一刀走全套：命令登记 → `IPC-COMMANDS.md`（协议级的那些）＋ `src/shared/ccm/<功能>.md`（各功能的命令逐格）重生成 → 冻结表 / 金样同拍 → `BUILD_ID`（§3.8）；开发分支只改代码与登记，后面几样在并进主线那一处重打（§3.7）。

### 2.10 层里按功能分文件夹

外面按层（上面几节），每层里按同一套功能名分文件夹；一个功能就是一个插件（§2.11）。功能名全仓一套，家是后端登记处的 `FEATURES`（`stream/inbound/registry/mod.rs`），有哪几个、名字与先后各层都照它，文档不另抄。一个功能里再细分的几块（如 sessions 里的读记录 · 起会话 · 终端 · 历史）是功能文件夹里的子文件夹；整包归一个功能的层见下表「后端整包」那一行。删掉任何一个功能都还要在的是**公共**，留在层的根上。

**每层的功能文件夹在哪**

| 层 | 功能那一份 | 公共 |
|---|---|---|
| 后端多功能包 | `control/<功能>/` · `faces/<功能>/`（功能文件夹的 `mod.rs` 只声明子模块，住着实现的几份逐份登在 `feature_edges_guard.rs` 的 `IMPL_MODS`） | 两个包根上的文件 |
| 后端整包 | observe · history · host → sessions；accounts · relay → accounts；files → files；deploy · footprint · dial → machines；assets → assets；plan → plan；screens → screens | `dial/remote_ask.rs`；platform · common · wire · agents · plugin 等别的包，主包里的 `stream/`（登记处除外） |
| 后端登记处 | `stream/inbound/registry/<功能>.rs` | `registry/mod.rs`（只拼，只点 `<功能>::FEATURE`） |
| 契约 | `src/common/cmd-wire/src/<功能>/` | cmd-wire 根上的文件 |
| 界面 | `src/frontend/ui/features/<功能>/`；文件窗口（`frontend/filewin/` · `common/filewin-contract/` · 壳的 `filewin/`）整块归 files | `features/` 以外的界面件，逐份登在 `tests/test-support/ui-public.ts` |
| 手机 | `ui/<功能>/`（有手机界面的那几个） | `ui/` 根上 `nav/` 等公共文件夹 |
| 共用资源 · 文案 | `src/shared/<功能>/` · `src/shared/ccm/<功能>.md`（生成）· `src/shared/copy/table/<功能>.json` | `shared/` 根上别的，逐项登在 `SHARED_COMMON`；`copy/table/common.json` |

「一份文件归哪个功能」的认法只有一份：整包表与按功能分文件夹的那几层（后端 `control/` · `faces/` · 界面 `features/` · 手机 `ui/`）住 `tests/test-support/feature-packages.json`，界面（`feature-of.ts`）与后端（`feature_edges_guard.rs` 的 `feature_of_file`）都读它。契约与 `shared/` 的功能文件夹不在这份认法里，`feature_of_file` · `featureOf` 把它们算公共；`shared/` 根上与文案表的功能份的名字由 `features-folders.vitest.ts` 判。

**登记处：三层各一个，功能只在自己那一份里登**

- 后端：`registry/<功能>.rs` 一个 `FEATURE`（`wire/spec.rs::Feature`：命令 · 主题 · 成品 · 只命令行的子命令 · 一句话 · 单开的 skill），只有常量与字面量表（剥了注释与串不出 `fn` 这个词；只命令行子命令的处理器是闭包，算字面量）；`FEATURES` 一行一功能。
- 界面：四张汇总表——`UI_FEATURES`（`features/index.ts`，栏顶入口 · 快捷键动作，由栏顶清单 `global-dests.ts` 与快捷键表 `keybindings/actions.ts` 读）· `SETTINGS_HOOKS`（`features/settings-hooks.ts`，只设置面板读）· `MOUNTS`（`features/mounts.ts`，只主窗读）· `PORTS`（`features/ports.ts`，功能之间要对方的口，主窗 · 查看器窗 · 设置面板起步时各装一次）；功能那一份是 `features/<功能>/index.ts` · `settings-hook.ts` · `mount.ts` · `port.ts`，只 import 与一个字面量。会话这一侧另给插件开两个挂的口，经 sessions 的 `public.ts` 转出、它自己不认插件：会话头的插件槽（`session-head.ts::onHeadTool`）与卡上的格口（`record/prose-cells.ts` 的 `onProse`：回复正文块建好时，把那一行上插件附的格与换这一块的口交给登了的插件，插件交回要排的树；后端扩展点 `record_cells` 的界面那一侧，§2.11）；同一份里还有认编号那一格 `onRefs`（正文里提到的编号由登它的那一个插件认、挂标题，最多一个登，再登就换掉）。
- 手机：`MOBILE_FEATURES`（`ui/MobileFeatures.kt`）一行一个有手机界面的功能，功能那一份是 `ui/<功能>/<名>Feature.kt`；导航图与注入表只读汇总表。

**功能之间只经公开面**

| 层 | 公开面 | 判据（量到的边 ⊆ 清单 `needs`） |
|---|---|---|
| 界面 | 对方子块的 `public*.ts`（只转出）；sessions 与 accounts 之间不长边，经 `PORTS` 的口 | `tests/frontend/ui/feature-edges.vitest.ts` |
| 手机 | 对方标了 `@FeatureApi` 的顶层声明，或 `ui/nav/HostPorts.kt` 的宿主口 | `FeatureEdgesTest.kt` |
| 后端 | 多功能包（faces · control）里对方功能文件夹的 `public.rs`（只有 `pub(crate) use …;` / `pub use …;` 转出行）：包里 `pub(crate)` 对整包开着、编译器挡不住，由 `tests/backend/stream/feature_public_guard.rs` 判，点到对方功能文件夹时包名后只许是 `<功能>::public::…`；整包归一个功能的（history · accounts …）照包自己的 `pub` | `tests/backend/stream/feature_edges_guard.rs` |

功能之间的依赖只登在依赖方自己的 `needs`（`registry/<功能>.rs`）里，至少包含三层量到的边；三份判据各判本层量到的 ⊆ `needs`，「登了没量到」不判（三层各跑在 cargo · vitest · gradle 里，没有一处看得见全部；多登只会让 `features-set` 多拒）。清单本身由 `feature_edges_guard.rs` 判：`needs` 里的名字都在 `FEATURES` 里 · 内核不 needs 可选 · 可选之间不成环。

欠账上限对着与 main 的分叉点只许变小：`tests/common/guard-core/exit_debt_base_tests.rs` 的 `CEILINGS`（两张 `PUBLIC_DEBT_CAP` · `REGISTRY_DEBT_CAP` · `PAST_PUBLIC_CAP`；分叉点上还没有那份文件的，没有基线可比）。

**欠账：还没收的越界登表、只许减**

- 公共件点名功能：后端 `feature_edges_guard.rs` 的 `PUBLIC_DEBT`（`stream/` 里点名功能的那几份也在这里）· 界面 `public-no-feature.vitest.ts` 的 `PUBLIC_DEBT`。每行写为什么（后端那张另写哪一步收）。
- 登记点名的实现不在自己功能里（登在 A、实现在 B，或实现住公共位置）：后端 `tests/backend/stream/registry_owner_guard.rs` 的 `REGISTERED`，一条路径链一行，带理由与哪一步收、条数 == `REGISTRY_DEBT_CAP`；登记用语（`wire::spec` · `wire::Topic`）不算。界面与手机的登记文件只 import 与字面量，由各自的登记处判据管。
- 后端越过对方公开面（多功能包里点名别的功能的内部，没经它的 `public.rs`）：`tests/backend/stream/feature_public_guard.rs` 的 `REGISTERED`，一条路径链一行，带理由与哪一步收、条数 == `PAST_PUBLIC_CAP`。

**加一个功能要动哪几处**

1. 后端：`registry/<名>.rs` 一个 `FEATURE`，`registry/mod.rs` 的 `FEATURES` 加一行；实现进 `control/<名>/` · `faces/<名>/`，或新开整包（`feature-packages.json` 登一行）。
2. 契约 `cmd-wire/src/<名>/`；文案 `copy/table/<名>.json`；命令参考 `shared/ccm/<名>.md` 照 `FEATURES` 生成（并进主线那一处重打，§3.7）。
3. 界面：`features/<名>/` 与它的 `index.ts`（要设置页 · 主窗接线 · 口的，再登那三份），汇总表各加一行。
4. 手机（有手机界面才做）：`ui/<名>/<名>Feature.kt`，`MOBILE_FEATURES` 加一行。
5. 要用别的功能的：经对方公开面，在自己的 `needs` 里登对方（内核不许 needs 可选，可选之间不许成环）。

### 2.11 插件：只有一种，按台开关

插件只有一种：一份插件清单 ＋ 同一套接口（往内核登什么：命令 · 主题 · 成品 · 只命令行子命令 · skill · 起来时跑的 · 在用户机器上写什么 · 扩展点那一格；从内核要什么：`needs` 里点名的那几个插件的公开面）。内核不认识任何一个插件，只认插件清单与接口。插件之间差的只是程度：要内核多少（`needs` 多少），与跟内核接在哪（绑定）。绑定是适配层：换绑定不改接口、不改插件自己；插件没有 ccm 能不能跑，是插件自己的分层，不是插件系统的分类。

**两种绑定，进同一个登记处**（`stream/inbound/registry/bind.rs`）：

| 绑定 | 插件清单从哪来 | 命令怎么跑 |
|---|---|---|
| 编进 ccm | 登记处那一行的数据部分（`wire/spec.rs::Feature`，各插件那一份在 `registry/<名>.rs`，`FEATURES` 一行一个） | 进程内调函数 |
| 独立进程 | 这台的插件名单 `plugins.json`（一行一个：名字 ＋ 程序的绝对路径；写口只有帧命令 `plugins-add {path}` · `plugins-remove {name}`，`control/machines/plugins.rs`）：ccm 起一次那个程序，标准输入写 `hello`，它标准输出头一行回插件清单（`cmd_wire::plugin::manifest::Manifest`，接口版本要在 ccm 认的那几个里） | 问一次起一次、答完就退：标准输入写 `hello` 与要问的那一行（调命令 · 起来时跑的），标准输出头一行仍是插件清单、后面是回答的那几行（形状 `cmd_wire::plugin::frame`，问法 `registry/link.rs`） |

运行时的全集是编进来的在前、名单投的照名单先后（`Bound::all`），一个进程只拼一回；分派 · hello · `--commands` · 开关矩阵都认它。生成物（命令形状表 · 协议参考 · 形状指纹）只认编进来的 `FEATURES`。名单里那一行的插件名撞了前面的 ⇒ 那一行跳过、不进全集。问不成的插件仍在全集里、没有命令，它那一格是 `gap`：问不成的码五种（`not_found` · `exited` · `timed_out` · `contract` · `interface_version`），另有命令名撞了前面的那一种（`name_taken`，整个 `gap`，不覆盖、不改名）。独立进程插件清单里的文字格（名字 · 一句话）归插件、原样画，不进 ccm 的文案表。

**内核与可选**（插件清单上的 `tier`）：内核插件一直在；可选的按台开关。此刻编进来的可选插件是 plan · assets · translate，其余是内核（以各插件那一份的 `tier` 为准）。关了哪几个是那台的机器配置 `features.json`（落盘声明 `relay_route_core::FEATURES_FILE`，只记关了的；没有这份 ＝ 全开），每个进程头一次用到时读一次，常驻那一份改了要重启才生效。插件名单只管有没有，开不开照 `features.json`。关掉 ＝ 这台不接它：它登的命令 · 主题 · 成品 · skill · 起来时跑的 · 两端的入口都不出现（hello 的 `features` 里那一格是 `off`），盘上的数据留着、足迹里列得出来。内核的、被开着的插件 `needs` 着的不许关（帧命令 `features-set` 当场拒、一个字节不写，`wire/spec.rs::refuse_off`）；各台开没开看帧命令 `features-matrix`。两端照那台 hello 的 `features` 摆插件的入口（手机判开没开只在 `core-claude` 的 `featureOn`）。对外叫「插件」；agent 自家的插件叫「{家名} 插件」。

**扩展点**：内核在插件清单上开格、插件来填，签名住 `wire/spec.rs`，都照 `FEATURES` 先后、开着的才调：`record_cells`（读记录时给每一行附一格；界面那一侧是卡上的格口，§2.10）· `need_items`（这台计划里要人看的条目，并进需手动）· `relay_tap`（各台常驻流上每一格 `relayed` 转出去之前交它看）。

**插件之间的口**：界面 `PORTS`（§2.10）· 手机 `ui/nav/HostPorts.kt`；后端照 `needs` 经对方的公开面（§2.10「功能之间只经公开面」）。

### 2.12 开发调度（`src/devsched/`）

开发调度（`devsched`）把开发机上的编译 · 测试 · 检查 · 打包派到有空位的机器上跑，输出与退出码原样回来，同时管住每台的资源、工作区与编译缓存、隐私与信任。它不是后端的一部分，也不依赖 ccm：开发机上一个调度端（`sched`）、编译机上一个小的编译节点（`node`），两者之间的帧在 `wire`，什么出本机、出到哪台（排除清单 · 送出清单 · 信任级别）在 `policy`，下档 · 摘要 · 解包在 `fetch`，端到端判据在 `e2e`；编译机上只放节点，不装 cc-monitor 后端、不管会话、不放账号、不进 `machines.json`。机制与策略分开：调度端与节点只给事实与机制，「先派哪台 · 几个位 · 什么只本机 · 哪个项目不去哪台」写在主机表与项目配置里（写法见 `src/devsched/sched/CONFIG.md`）。开发机上派活只有 `devsched` 命令行一个入口，快检 · 门禁照旧直接敲它。它自己一个 workspace（`src/devsched/Cargo.toml`），不链 ccm 的任何一个包，只与后端共用收场核心 life-core（§2.13）。

- **每台一个根**：主机表那一行的 `base` 是节点在那台的根，那台上调度只碰它：节点程序与状态在 `<根>/state/`，各项目的树在 `<根>/projects/<项目>/<树名>`，环境声明各项在 `<根>/env/`，它们的缓存在 `<根>/cache/`（布局 `node/src/root.rs`）。根只给节点用：节点起来先认属主（`<根>/state/root-id`，hello 报它），根里有别的东西就不用它；连那台之前先查根的属主与权限，不过就不推不跑。
- **环境声明**：编译机上该有什么由项目自己写一份进仓（cc-monitor 是 `.devsched/tools`），一项一块（取包 · 装 · 进 PATH · 环境变量 · 探测与能力 · 预热 · 常驻服务）；调度与节点不认任何具体工具，那台有哪些能力由调度端照声明交一趟环境作业探出来。`devsched --env` 逐台对账、缺的补装；申请里的 `need=<能力>` 只派对上账的那台。
- **收场五级**：节点只有一套收场动作，从轻到重 `refuse` 拒新活 · `shed` 停手上最新的一趟 · `exit` 停全部、退 · `clear` 退并清产物 · `wipe` 退并清根，每一级含前面各级；什么时候走到哪一级由主机表那一行的 `on=` 定（`<种类><比较><阈值>:<级>`），由调度端合好经 `--on` 交给节点。种类与判法见 §2.13，写法见 `src/devsched/sched/CONFIG.md`「收场」。

### 2.13 收场：一套核心，触发与动作分开

进程怎么收场只有一份机制，住共享 crate `src/common/life-core/`（只依赖 std 与 libc，帧要的 `serde` 是可选特性；开发调度、后端与 platform-core 链同一份）：五级从轻到重（拒新 · 停手上最新的 · 停全部并退 · 退并清产物 · 退并清根，每一级含前面各级；级在 `trigger`，照级动手的入口是 `ladder`）、每台可配的触发（闲多久 · 断了多久 · 账号线程 · 我们名下的进程 · 可用内存 · 内存压力 · 盘剩 · io 压力，一份写法、一处解析、一种判法，`trigger`）、同台同账号只一个（`single`）、只在给定的根下清（`wipe`）、按 pid 停一个进程（`stop::ByPid`）。触发与动作解耦：它只出机制，什么时候收、收到哪一级由用的一方的配置定（编译节点照主机表那一行的 `on=`，由调度端合好经 `--on` 交给节点）；会写盘的 `single` · `wipe` 在 `root` 特性里，开发调度那一侧开，后端不开。

常驻后端链的是不写盘的那几件：没有 pidfd 时停一个进程的把手就是 `stop::ByPid`（`platform/signal.rs` 包着它，不另留一份）；自己什么时候退照那台「退出行为」的 `on`（§2.8），写法 · 解析 · 判法都是这一份 `trigger`，常驻认的级只有 `refuse` · `exit`、不认量不到的 `procs`，判法 `exit_policy::WindDown`，它要的计时住 `stream/entry.rs::serve_listening`。

后端到点自己醒的不止闲退这一处：凡到点要判一件事、而那一刻没有事件来的（子运行久未动静 · 额度到重置时刻重读 · 会话输入队到点再看 …；瘦客户端 `ccm --attach` 与托管进程里也各有一处，不在常驻后端进程里），都醒在一个真期限上、不是节拍，各在那一处就地放行、写清理由。有哪几处只登在 `tests/backend/no_timer_guard.rs` 的 `SELF_WAKE`（头注列着，判据逐处钉住），这里不另抄（§2.6）。

---

## 3. 各子系统：住在哪、谁调谁

### 3.1 会话流

| 段 | 住址 |
|---|---|
| 盯文件 · 出 `line` 帧 | 后端 `observe/watcher.rs`（每条连接一份） |
| 会话账本（活 / 可重连 / 已结束，单写者） | `observe/session_ledger.rs` |
| 记录解释（一行 → 通用记录） | `agents/<家>/`，Claude 的链与主线在 `agents/claudecode/` · `agents/mainline.rs` |
| 划段（一轮里哪几条收进「过程」） | `observe/recognize/turns.rs` |
| 子运行（子 agent）表 | `observe/runs.rs`，帧 `session_runs` |
| 帧定义与发帧 | 线上形 `src/common/cmd-wire/src/frame.rs`（`Frame`）· 后端在它上面的写字与丢帧规矩 `wire/mod.rs` · `stream/tap.rs` · 活卡 `observe/live.rs` · 主题表 `wire/topic.rs` |
| 收口 · 重放 · 就绪点 | 壳 `stream_source/` · `event_replay.rs` · `session_book.rs` · `stream_watch.rs` |
| 排版 | 界面 `events.ts` → `tabs.ts` → `render-stream-record.ts` → `cards/` |
| 手机 | `core-claude` 的 `link/`（常驻流客户端 · 帧解码）→ `app` 的聊天屏 |

谁调谁：watcher 写帧 → 本机套接字 / 远端链路 → 壳收口 → 通道 → 界面。冷读（`history-*`）是界面经通道直接问那台后端，壳只转运。

### 3.2 命令层

- **命令表**：后端每条入方向命令一行 `CommandSpec`（名字 · 一句说明 · 错误码 · 入参与回包的每一格 · 跑在哪一档），按功能分文件住 `src/backend/stream/inbound/registry/`：一个功能一份、一个 `FEATURE`，`registry/mod.rs` 的 `FEATURES` 列全；信封、取消、期限在 `stream/inbound/`。
- **一张表两个面**：帧面（长连接上的 `{op, args}`）与 CLI 面（`ccm -- --<命令>`，入参从 stdin 读一段 JSON 或 `--args-b64`）从同一张表派生；只上帧面的在登记行上写 `.stream_only(理由)`（答得了、只有界面用得着的写 `.ui_only(理由)`）。CLI 面认哪些子命令只问闸门 `stream::cli::is_subcommand`（派生的那几条 ∪ 不从命令表派生、只在 CLI 面的那几条：用法 ＋ 一句话 ＋ 实现，不归功能的在 `stream/oneshot.rs` 的 `ONESHOTS`，归功能的在那个功能的 `Feature.oneshots`，全集是 `oneshot::all()`）；`ccm -- <词>` 交不交后端由入口把同一问交给 `control::sessions::launch::ccm::route`。
- **协议参考从代码生成**：`IPC-COMMANDS.md`（协议级的那些）＋ `src/shared/ccm/<功能>.md`（各功能的命令逐格）由 `tests/backend/protocol_doc_gen.rs` 从命令表与帧类型写出，判据是「重新生成 == 仓里那份」；改了命令或帧之后那条判据红、现打的那份落在 `.build/golden/`，拷回仓里只经 `bless-golden.sh`（所有金样判据都是这一个写口，判据本身只比不写；重打生成物那一个入口调它，§3.7）。
- **写法与结局**（跨台写命令）：网会断、回执会丢，发出去的一方永远可能不知道对方做没做；能做的是让再发一次无害、不知道时照实说、能去问主人（被写的那一台）。每条命令在登记行上声明写法（`CommandSpec::write`，`wire/spec.rs::Write`），只能是这几种之一：`reads` 不改东西 · `target` 目标态（设成某值、收敛到某个数，做两遍 ＝ 做一遍）· `cas` 条件写（入参带主人发的版本，对不上回 `stale` 一类的码）· `keyed` 带键（入参带发起方铸的编号）· `action` 动作（前几种都做不到的，如按一个键：不许任何一端自动重交，界面不给「再点就是重试」）。会自动重交的只许目标态 · 条件写 · 带键；时刻与序号只用主人的钟，客户端的钟不进写命令入参。
  - **结局只分三态**：没发出 · 主人说了 · 不知道。经 `dial/remote_ask.rs` 问别台时，命令还没出本机是 `unreachable`，写出去之后链路断了是 `unsure`（不说成失败 · 离线 · 没送），跨台那一跳原样带回来。界面带 `machine` 的那一问走的 `control/feeds.rs::forward` 也照这三态分，能不能证明没发出只问连常驻那一层的 `backend_route::provably_not_sent`：没有那台的流 · 到期限没接上是 `unreachable`，那台不认 · 形状对不上 · 在等的满了照连那台的客户端那一码；请求写出去之后断开 · 等回话超时是 `unsure`（「链路中途中断 · 结果未知」）；那台拒了原样带回。
  - **结局簿**（`wire/outcome/`）：簿已建，挂上了一部分。带键的处理器经它进出（还没迁的照实列在判据 `tests/backend/wire/outcome/keyed_scan_tests.rs` 的 `NOT_YET`，每一行写着为什么还迁不动，迁完删那一行；此刻是 `bus-send` · `files-batch-run` · `session-attachment-commit`，这几条的重放仍由各自那份账兜）：主人在同一把锁里把「这个编号的结局」记进数据目录 `outcomes/<命令名>/<编号>/entry.json`，保留期不短于发起方最长会重交多久；同号再来原样回那份结局、标明是重放，同号正在跑当场回、不等，记着「在做」却没人攥着的读成断在半路。按编号问主人的帧命令 `outcome {cmd, key}`（入参回包与本体住 `wire/outcome/ask.rs`，处理器 `faces/sessions/outcome_face.rs` 登在 sessions 那一份命令表连接本身那几条旁边，写法 `reads`）回做了（原回包 ＋ 主人记下那一刻）· 没见过（再交无害）· 在做 · 断在半路（冷读主人那一份，不重交）。
  - 判据：`write_kind_tests.rs::every_command_declares_how_it_writes_and_named_fields_are_required`（每条都有写法，条件写 · 带键点名的那一格真在入参里且必填）· `tests/backend/stream/remote_ask_tests.rs` 的 `a_link_cut_after_the_ask_went_out_is_unsure_and_names_the_machine` · `tests/backend/control/feeds_tests.rs` 的 `a_forwarded_call_cut_after_it_went_out_is_unsure_not_offline`（`forward` 那一路）· `tests/backend/wire/outcome/keyed_scan_tests.rs`（带键的经结局簿 · `outcome` 登在命令表里）。
- **握手**：hello 带 `commands`（这台接受的命令）· `unavailable`（接得下、这台做不到的，带码）· `shapes`（每条 typed 命令的形状指纹，撤不撤得动算在里面）；出口据它置灰，不猜。
- **调用方**：桌面界面经 `chan.call(origin, op, payload)`，回包解码写在各 `*-reads.ts`；手机经 `core-claude` 的 `CoreLink`（`link/Link.kt`；一问一答由手机嵌的核心里那份 `resident-client` 发，同桌面）；脚本与 skill 走 CLI 面。

### 3.3 中转与账号轮换

**中转**（通信层面 B，`src/comms/outward/`）：本机远端同形，是那台常驻后端进程里的一条线程，对外端口由宿主 `relay/` 绑，进门要钥匙。凡经 `ccm` 起的会话都注入中转地址（`ccm` 在最终 exec 那一处问上游选择）；用户自己设了 `ANTHROPIC_BASE_URL`（不是我们那一形）时照样注入，那个地址进这条会话的上游描述（`accounts/relay/session_upstream.rs`，按来处存），中转按来处把直通请求发到那里、鉴权头原样，这条路上不记额度、不换号（鉴权是用户网关的，说不出是哪个号）；中转不在 ⇒ 直连用户的地址。它与起会话时接过来的出网代理（`HTTPS_PROXY` 一类）是两种代理：一个换 agent 的上游网关，一个是去上游那一路经的出网口，可同时有。中转只切流：路由键是两段不透明的路径前缀（agent · 账号），读成「哪一家、哪个号」、这一发走哪个上游、注入什么凭据都是上游选择（`accounts/relay/`）的事；表里没有那一行就拒，不回落到任何一家。monitor 对凭据文件零读零写。

**账号**：一个账号 ＝ 一个配置目录（`CLAUDE_CONFIG_DIR`），账号库由 `accounts/manage/` 建立和维护；订阅号的登录令牌由 `accounts/oauth/` 读与续；API 号的 key 只在它所在那台的凭据表里（§5「账号：隔离又同步」）。

**额度与轮换**：轮换的后端分两块 —— **基础功能层**（`accounts/quota/` · `accounts/rotation/` 除 `setup/` 外 · `accounts/relay/` · `faces/accounts/rotation/rotation_facts_face.rs` · `faces/accounts/rotation/rotation_act_face.rs`）只给信息、只执行动作；**配置编辑层**（`accounts/rotation/setup/` · `faces/accounts/rotation/rotation_view_face.rs` · `rotation_edit_face.rs` · `rotation_try_face.rs`）管界面与手写的配置，可以问基础层，基础层不认它（只认它交的 `rules::Adopted`，判据 `accounts/quota/layer_guard`）。两块只在 `faces/accounts/rotation/rotation_face.rs` 接上。

| 块 | 住址 | 做什么 |
|---|---|---|
| 额度账 | `accounts/quota/ledger.rs`（`~/.cc-monitor/quota.json`） | 每号每窗口的用量、重置时刻、被拒 · 超额。两个来源：中转经手的回包头（读法在适配层 `agents::quota_read_of`）· `quota-probe` 起官方客户端报的用量（`agents::usage_of`）。另记每窗口「1% ≈ 多少用量」：中转从应答流里数到的每发用量（`accounts/quota/spend.rs`，读法在流面 `spent`）÷ 读数涨的点数，量不到就空着 |
| 轮换存储 | 存取一处 `accounts/rotation/mod.rs`；账本 `~/.cc-monitor/rotation.json` 底本 ＋ `~/.cc-monitor/rotation.journal` 追加日志（底本之后的改动一次一行、带底本的代，压实时并进底本；`rules/book.rs`，第六版；配置那一侧经 `setup/uses.rs`）· 策略目录 `~/.cc-monitor/strategies/`（`setup/shelf.rs`） | `rotation.json`：这台载入的那一份策略副本 `plan`（代码 · 设置 · 版本；缺 ⇒ 这台不轮换；文件再改不跟，「本机用」再设同一份 ＝ 载入新版）· 每家本机池一份 memo（`pools`；约的叫醒只在调度进程里作数、不落盘）· 按会话 id 存在用的号 · 进哪个池子（`pool`：不轮换 · 本机池 · 自己一份 ＝ 只有它一个成员的池子，带它载入的副本与它记的；起会话 `noRotation` · `ccm --no-rotation` ⇒ 不轮换）· 会话侧的临时动作（拖出来的顺序 · 先不用的号）· 换号记录（理由存码 ＋ 数原样）。策略文件都是用户自己的，没有随包策略 |
| 事实 | `accounts/quota/facts.rs`（拼装在 `relay/rotate.rs` 的 `Hop::facts`） | 每个号的用量 · 重置 · 用速 · 1% ≈ 多少用量 · 被拒 · 超额 · 登录；只读额度账 ＋ 账号库 ＋ 登录，换一份策略不变 |
| 节点 | `accounts/rotation/nodes.rs` | 事实或设置变了的那一刻（读数 · 被拒 · 续期失败 · `quota.json` · 账号库 · 策略目录 · 会话那一条）；全进程一条通道，判的缓存与推送只订它。重置这类已知时刻不走它，判的那一侧记成下一个节点时刻 |
| 判 | `accounts/rotation/rules/decide.rs`（`turn`，纯函数）· `rules/standing.rs` · 策略文件里的 `decide(pool)`（一判给池里每条会话分号，分号 · 换号代价是原生积木 `share` · `weigh`） · 积木库 `src/shared/accounts/rotation/lib.rhai` | 「换不换、换谁」全在策略里；一家开着轮换的会话是一个池子，一判叫一次策略；后端只照策略给每条会话交的先后取第一个事实上发得出去的号（`standing`）、停发、兜底 |
| 推演 | `accounts/rotation/rules/simulate.rs` | 离散事件推演，每个事件点调的是同一个 `turn`；每号照自己量出来的用速涨，量不到不编数 |
| 策略文件 | `accounts/rotation/setup/shelf.rs`（目录）· `setup/script.rs`（JSON 头 ＋ Rhai 代码）· 代码在沙箱里的调用 `rules/code.rs` · 沙箱 `accounts/rotation/strategy/` | 一份策略一个 `.rhai`，文件名即 id；没有随包策略；`strategies/v3/` 里第三版的旧脚本不加载，界面只说有几份没加载、是哪几份（`shelf::old_files`） |
| 换 | `accounts/relay/turn.rs` · `rotate.rs` | 中转那一发里只在节点上判（结论缓存到下一个节点）、备料（订阅号：鉴权头换成那个号的令牌，请求体里的身份格一起换；按量号：照它在 key 表里那一行）、记一条。不重启进程 |
| 血缘 | `src/backend/history/lineage.rs`（`~/.cc-monitor/lineage.json`） | 谁起的谁，只在中转那一路认 |
| 帧面 | 基础层 `faces/accounts/rotation/rotation_facts_face.rs` · `rotation_act_face.rs`（拖出来的顺序 · 现在用）；配置层 `faces/accounts/rotation/rotation_view_face.rs` · `rotation_edit_face.rs` · `rotation_try_face.rs`；接线与 `quota-read` 在 `faces/accounts/rotation/rotation_face.rs` · `faces/accounts/quota/quota_rows.rs` | `quota-read` · `rotation-*`（策略目录 · 这台用哪份 `rotation-plan` · 会话进哪个池子 `rotation-join` · 一个会话 / 一份策略 / 这台池子的 `rotation-view` · 设置 · 拖出来的顺序 · 现在用 · 试跑）；quota-warm 读的「该不该发一句」判在 accounts（`rules::decide::warm_verdict`），`quota_rows.rs` 只照它写那一句与几点再看 |

谁调谁：agent → 中转 → 上游选择（问轮换、拿令牌）→ 上游；回包头 → 额度账；界面 / 手机 / skill 经 `quota-read` · `rotation-*` 读写，不自己判。

两份账本的版本照声明（`relay_route_core::QUOTA_FILE` · `ROTATION_FILE`）：读得懂声明的下限到这一版，低于这一版的经升级步读进来；盘上比下限还老 ⇒ 读不懂，照实说格式太老：读的照上一份读懂的、写一律拒、原文不动，需手动那一页列出它（`accounts/rotation/mod.rs::read_at`；这一点不照 INVARIANTS §2.2 那条通用的「比下限老当没有」，别的读法见那一节）。桌面设置页与会话面板、手机都经 `rotation-*` 命令读写。

### 3.4 文件

- **窗口**：`cc-monitor-filewin`（独立包 `src/frontend/filewin/`，egui，一窗一进程）经父子管道只说 `call` / `subscribe`；开窗那一侧在壳 `filewin/`，契约在共享 crate `src/common/filewin-contract/`。配色读同一份界面令牌。
- **读**：后端 `files/`（常驻文件名索引 · 列目录 · 元数据 · 按块读 · 按内容搜）。
- **写**：只经那台后端的文件管理面 `files/write.rs`（`Door::peek` · `Door::put` 带期望值 · `files-delete` …，规矩见 INVARIANTS §4），本机远端同一条路；上传块 · 解压 · 提交在 `files/upload_chunks.rs` · `files/extract.rs` · `files/commit.rs`。monitor 碰用户文件只有这一个开口，只差 `origin`。
- **传输**：两台之间搬字节归原生那一块的 `transfer-copy`（`control/files/transfer_copy.rs` 编排；SFTP 腿 `control/files/transfer.rs` 经 `dial/` 写暂存区，不走 SFTP 的走分块腿，远端那台的 `files-commit-upload` 提交）；下载的本机落点也由它写（过同一套路径解析，经帧面分派交来的写句柄）。
- **手机**：文件屏（`app` 的 `ui/files/`）读写都问那台后端的 `files-*`（经这台的常驻流，入参与桌面窗口同一套切法：`root` ＝ 当前目录、`rel` ＝ 一段名字）；手机进程里没有后端，`transfer-copy` 用不上：上传走块形（`files-stage-chunk` → `files-commit-upload`，同名那台问、答了同一份暂存件再交），下载走 `files-read-chunk`；分块那一圈在嵌的核心里（`chunk-core`，桌面同一份），本机那一份交文件描述符。手机经 SFTP 只剩部署那两处（写规矩 `Deploy`，与后端同一种）。

### 3.5 终端与 tmux

起一个会话拆成三个平面，最后那次 exec 必须发生在用户自己的终端进程里——pid 要等于 pidfile 名，tty 与 Ctrl-C 要落在 agent 上，`tmux attach` 要占住调用者的终端：

1. **计划面「跑什么命令」** → 那台后端出成品，**永远只是一行 `ccm …`**（`control/sessions/launch/launch_render/`：帧命令 `session-open` 回包里的 `line`，本机远端同一条）。环境、中转地址、身份标记由那台的 `ccm` 在最终 exec 那一处定（`control/sessions/launch/ccm/`）。
2. **执行面「在那台真的建 tmux」** → 后端 `control/sessions/launch/mod.rs`，argv 直传、不过 shell。后台起（`session-open` 的 `run: tmux`）整个在这一面做完，不开窗。
3. **开窗面** → 只能是用户面前那台的前端：后端在远端，开不了用户面前的窗。

**在终端里打开**（桌面）：

- 远端：那台后端 `session-open` 回那一行（接回一个 tmux 会话就是 `ccm -- --attach <名>`）→ 本机后端 `terminal-ssh` 把它包成这台终端方言的一行 `ssh -t … -- 'bash -lic …'`（本体 `dial/terminal.rs`；Windows 上是 PowerShell 那一形，ssh 客户端用全路径）→ monitor `open_terminal_window` 开窗跑它。
- 本机：同一条路，本机也是一台。本机后端 `session-open` 回那一行 → `terminal-ssh` 照本机方言渲成要跑的那一串（不走 ssh：命令原样，给了目录就进那个目录，都不给就是本机登录 shell；本体 `dial/terminal.rs` 的 `local_line`）→ monitor `open_terminal_window` 只开窗。
- 界面只经 `src/frontend/ui/features/sessions/terminals/terminal-open.ts` 走这条，monitor 只开窗、不拼命令。开窗挑终端：设置里指定的 → 系统出口（`xdg-terminal-exec` · `x-terminal-emulator`）→ 常见终端逐个探；都没有就不开窗、说清楚去设置里指定（`launch_tests.rs::the_terminal_is_picked_by_setting_then_system_exits_then_common_ones` 钉着）。

**在终端里打开**（手机）：手机开自己的终端（`core-terminal` ＋ 自己那条 SSH），在里面附着会话。进哪儿一问那台后端 `session-open`（恢复 · 接回 · 进 / 建一个空会话 · 只进一个目录四形，回那台渲好的那一行），手机原样敲进自己的终端（`src/mobile/core-claude/src/main/kotlin/com/ccmonitor/mobile/core/claude/link/Sessions.kt` 的 `SessionOpen`）；列会话 · 结束 · 抓屏 · 送字 · 推公钥也都问那台核心（`terminals-list` · `kill` · `terminal-preview` · `terminal-input` · `authorized-keys-add`）。手机一条 shell 命令都不拼，有没有 tmux 也照那台 `session-open-facts` 说的。

**tmux 这一面**（都在后端）：

| 事 | 住址 |
|---|---|
| 送键 · 杀会话的三道门 | `control/sessions/terminals/gate.rs` · `control/sessions/terminals/gate_rules.rs` · `control/sessions/terminals/kill.rs`（INVARIANTS §34） |
| 会话打标 `@ccm_sid` | `control/sessions/terminals/identity_tag/mod.rs`（INVARIANTS §30） |
| 终端名单 | `control/sessions/terminals/mod.rs`（`terminals-list`） |
| 往会话里送字 · 送键 | `terminal-input`（桌面终端管理页 · 手机聊天屏都走它） |
| 看画面 · 跟随 | `control/sessions/terminals/capture_pane.rs` · `control/sessions/terminals/terminal_follow.rs`（托管终端那一臂读它自己的画面，`control/sessions/terminals/mod.rs`；等报到超时也照这一屏说），帧 `terminal_screen`，壳的分派直接交会话流句柄（`event_replay.rs`，撤流时它替界面退订） |
| tmux 观测 | `observe/tmux_observe.rs` · `control/sessions/terminals/tmux_hook.rs`（事件，不轮询） |

### 3.6 文案表

- 对外的每一句话都从一张表来：`src/shared/copy/table/` 底下按功能分的各份，互不相交、并起来就是那一张表（键 → 每种语言一句 ＋ 具名插值点；`rules.json` · `terms.json` 是写法规矩与用词表）。
- 取文口各一份、读同一张表：Rust `src/common/copy-core/`（后端 · monitor · `creds-core` 共用；表的编译期内嵌只在 `src/common/copy-table/`，叶子入口头一件事 `copy_table::install()` 交给 copy-core，还没改成装表的叶子照旧取 copy-core 里过渡那一份，名单在 `tests/common/copy-table/lib_tests.rs`、只许减）· 界面 `copy-table.ts::copyText`（Vite 读）· 手机 `core-rs` 的 `copyText`（经 `Core` 调手机那份 `.so` 里的 `copy-core`，时长同）。
- 键必须是字面量，参数名集合等于表里那一条的 `args`；判据 `tests/copy/copy-table.vitest.ts`，手机生产源码不写死界面中文由 `src/mobile/app/src/test/kotlin/com/ccmonitor/mobile/copy/MobileLiteralsTest.kt` 钉。
- 描述数据与状态的句子由核心写（§2.9），出口只取自己骨架上的字。
- 对外的字只从这张表取（插件页上的插件名也取表里那个名词）。唯一不进表的是独立进程插件在插件清单里交的文字格，归插件、原样画（§2.11）。

### 3.7 生成类型

线上类型只在 Rust 写一份，别的都从它生成，生成物勿手改：

| 生成物 | 从哪来 | 落在哪 |
|---|---|---|
| 线上类型（TS） | ts-rs 的 `export_bindings`：后端与壳两棵 workspace 里凡是依赖 `ts-rs` 的包（名单照 `cargo metadata` 现算） | `src/frontend/ui/generated/`（按功能分份） |
| 命令表 · 帧表 | 从类型现算写文件的那几条判据：命令形状表 · 帧表 · 界面命令表 `TypedCommands`（总表 ＋ 每功能一份） | 形状表与帧表（`frame_shapes.rs`）编进 `cmd-wire`；界面命令表在 `src/frontend/ui/generated/` |
| 协议参考 · ccm 命令参考 | `tests/backend/protocol_doc_gen.rs`（§3.2） | `src/doc/IPC-COMMANDS.md` · `src/shared/ccm/<功能>.md` |
| 手机 Kotlin（线上类型按功能分份 ＋ 命令表） | `tests/scripts/gen-kotlin-wire.mjs` 读重打后的 TS 声明与界面命令表 | `src/mobile/core-wire/…/core/wire/gen/` |

重打只有一个入口：`tests/scripts/generated-drift.sh --write`（`npm run gen:types` 调它）；`--write` 同一趟里跑从类型现算写文件的那几条判据（形状表 · 界面命令表 · 帧表 · 协议参考与 ccm 命令参考），金样只拷回这一趟落下的（`bless-golden.sh --newer`）。不带 `--write` 是重打再比：重打线上类型与 Kotlin（不跑那几条判据，它们各自就是判据），再看各 `generated/` 目录下与提交不同的，快检末尾与门禁 `generated` 格都调它。生成物只在并进主线那一处重打一次：各开发分支不提交重打的生成物（线上类型 · 命令表 · 手机 Kotlin · 协议参考 · 金样 · `BUILD_ID`），各分支并到一起之后统一重打；合并 · 推送 · 发版也只由那一处做（[RELEASING.md](RELEASING.md)）。

手机按类型读回包的命令就是 `cmd-wire` 那张 `calls!` 表（不经反射；写回与 Rust 逐字节同，金样 `tests/__fixtures__/wire-replies.golden.json` 钉）。手机嵌的 Rust 核心与 Kotlin 之间那一层（JNI 交上来的几样事 · 几个口的回值 · Kotlin 交进去的拨号请求与同名那一答）形状住 `cmd-wire` 的 `phone` · `dial`，同一个生成器出 Kotlin：缺一格就是两端契约对不上（报一次、不补默认值）。核心不先解再转：回包原样交 Kotlin，由生成的类解那一次；只有记录那一格在核心里一条一条判认不认得（`record::mend_records`，认不出的成「认不出的记录」那一条，文案在核心）。

### 3.8 格目录与 `BUILD_ID`

- **身份**：`src/backend/common/id.rs` 的 `BUILD_ID` 是这份后端二进制的身份，编进字节里的身份戳（`CC_MONITOR_BUILD_STAMP`，住主 crate `lib.rs`）。换不换后端只按它判：桌面按内嵌字节自报的那个 id，手机按自己带的那个，远端那台自报的 `build_id` 对不上就要换。
- **什么时候打**：加 / 删命令、改帧形、改冻结格时，各分支并到一起、进主线那一刻打新号（开发分支不打，§3.7）（`tests/scripts/bump-build-id.sh`：改 `BUILD_ID`，子命令集变了就把指纹历史表里最老那行换掉），再 `tests/scripts/re-embed.sh` 重铺内嵌字节。
- **格目录**（§2.9）与 `BUILD_ID` 同拍：新格进目录、金样重写（都在并进主线那一处，§3.7）、冻结格只许加，判据 `tests/backend/faces/cells_catalog_tests.rs`。

### 3.9 手机（`src/mobile/`）

各模块管什么只写在 [src/mobile/README.md](../mobile/README.md)「模块」那张表里。

谁调谁：`core-rs` 里那份 `resident-client` 用 Kotlin 交的拨号请求开链路跑 `ccm -- --resident-attach`（与桌面连远端同一条路、同一份后端），交上来的事 → `core-claude` 照生成的类解 → `app` 排版；`core-ssh` 那层跟着它报的通断换连接。手机与桌面共吃同一批冻结格与金样（IPC-PROTOCOL §7）；界面令牌两端同一份 `src/shared/theme/tokens.css`（`core-ui` 构建时生成 Kotlin 那一份）。

插件在手机上也是一个功能一份：`ui/<功能>/<名>Feature.kt` 登自己的目的地 · 注入表 · 机器页上的块（`MobileFeature`），汇总表 `MOBILE_FEATURES`（§2.10）；抽屉与机器页照那台 hello 的 `features` 摆入口，关了的插件那一台不出现；设置里的插件页摆当前那一台每个可选插件此刻的样子（内核的不列）（那台 `features-matrix` 的本机那一列，字照那台写的），拨开关交 `features-set`，没生效时页底一条 ＋ 重启（`ui/settings/PluginsScreen.kt` · `PluginsBoard.kt`）。

重问节奏归出口：几台合一份的那几样（需手动 · 搜内容），逐台问与合在核心做一次、出口一圈只问核心一次（同桌面「界面问本机后端一次」）；什么时候再问一圈（推送 · 换了一条流 · 没答上之后退避）· 去抖 · 留上一份在出口（手机 `ui/sessions/asks/NeedsBoard.kt`，桌面 `needs-book.ts`），核心不主动推合好的成品。

### 3.10 组

组只有一种：一群会话 ＋ 一个名字。桌面标签页、手机分组、cc-bus 的范围、agent 问自己在哪几组，读的都是 `groups-read` 这一份（`src/backend/history/groups.rs`）。

组是跨机器的集合：没有哪一台是它的主人，跟着组员走。每台只存自己有组员的那一片；名字带「几时起的」（`named`）抄进每一片，读时取最新那份。例：A 连 C · D，B 连 C · E，B 把 c（在 C）与 e（在 E）收成 g1 ⇒ C 存「g1：c」、E 存「g1：e」，B 自己没有组员就不存；A 读到「g1：c」，B 读到「g1：c、e」。

| 事实 | 住哪 | 谁写 |
|---|---|---|
| 组那一片 `{id, name, named, made}` | 每一台有组员的那台 `history-metadata.json` 顶层 `groups` 那一节（只记这台有组员的组） | 那台后端：进组时抄进来、最后一位出组时删（`sessions-batch move` 在那台的本体 `groups::move_here`）；`rename` · `dissolve` 由收到 `groups-write` 的那台发给各片 |
| 组员关系 · 固定 | 会话那一台的注解，条目上的 `groups` · `pinned` 两格 | 组员关系：`sessions-batch move`，那台 `move_here`（与那一片同一把锁里改）；固定：`history-annotate`（`pinned`） |
| 隐藏组（id 保留 `hidden`，`kind = hidden`） | 不住盘：每台 `groups-here` 都带它，组员是这台活会话里 `session_hidden` 判为隐藏的那几条 | 进出只经 `sessions-batch move`：只写单条那一格（注解 `hide`），进时同一次写取消固定；不能改名、解散（`can` 两格为否），合并时排最后 |

谁调谁：
- 读：出口问本机后端 `groups-read {}`（问哪几台照本机后端自己的机器表，`Table::asked`：本机 ＋「连接这台」开着的；出口不交名单）→ 本机后端经 `remote_ask::ask_each` 问各台 `groups-here`（本机同进程，别的台经 `--resident-call` 问它的常驻）→ 在这里合一次（`face_core::groups::merge`，纯函数，手机核心调同一份）：名字取 `named` 最新的那一片、组员照各台、组头计数（需手动 · 在跑 · 后台）在这里数。组 id 全局不重，注解上只记 id；某台这一问没答 ⇒ 用它上一次答的那份（本机后端内存里一份，也记进这台的上次值 `cache/last-seen.json`，本机后端新起时照盘上那份出）、那台的组员画成看不见、名字取自它的标「上次所知」；哪一片都没有记录、只有组员指着它 ⇒ 名字缺、组员照出。够不着的那台照实看不全，不经别台转问。
- 写：建组只向本机要一个 id（`groups-write make`，不写盘：一个组员都没有的组不住任何一台）；进出组交本机 `sessions-batch move`（带整份记录，本机照会话所在那台扇出、回包一句带撤销）；改名 · 解散交本机 `groups-write`、只带组 id（改名再带名字），发给哪几片由本机后端定：先经 `ask_each` 问各台 `groups-here`（问哪几台同读那一条），只发给有这一组（记录或有会话指着它）的那几片，转过去的那一问只写那台自己，回包 `sent {missed · undo}` 照实列出没送到的那几台与为什么、解散带撤销那几问（照 `sessions-batch` 一问的上限切开）；没送到的记进这一端的待补（`history/groups_owed.rs`，`groups-owed.json`），那台下一次答 `groups-here` 时照它那一片判一次、该补的补发。
- 哪台的组那一片变了，那台 watcher 推 `changed {groups}`；本机后端那几条常驻流里哪台接上 · 断开也推一声（`control/feeds.rs`）。出口照它重问。跨台只走 `ask_each` 这一条，不另开问法。

---

## 4. 数据放在哪

monitor 与每台后端自己的文件都在那台的 `~/.cc-monitor/`。有哪些、谁写、删了会不会丢只看 [INVARIANTS.md](INVARIANTS.md) §2.1 那一张（判据两向对拍）；后端自己那几份的声明、版本与读写口见 INVARIANTS §2.2。

只读的外部数据源：`<agent 家>/projects/**/*.jsonl`（会话内容）· `<agent 家>/sessions/<PID>.json`（活跃会话，PID ＋ `procStart` 双校验）· `<agent 家>/tasks/<sid>/`（Task 面板），都由那台后端读。

几个进程之间交接的那几份的格式、编码约束（UTF-8 无 BOM）、原子性与切到终端那一套 → [IPC-PROTOCOL.md](IPC-PROTOCOL.md) §9。每个文件的完整路径在设置的「数据位置」页。

---

## 5. 关键设计选择与理由

每条都是「为什么不能用别的方案」。规矩本身由判据钉着的那几条只写在 INVARIANTS，这里不重复：顺序靠 `seq` 不靠后端保序（§5 · §9）· 判活要 PID ＋ `procStart`（§6）· 拉前三重校验（§7）· 长耗时同步调用走 `spawn_blocking`（§10）· 浮层真挂 `document.body`（§13）· 启动重放贴底不抖（§21）。

### 零侵入：只读 agent 的数据源

后端只读 `projects/` 与 `sessions/`。写入一律是用户显式触发，而且只经那台后端的文件管理面：删历史会话只收 sid（`files-delete-session`）；从某一轮分叉只新增一份 `<new-sid>.jsonl`，`O_EXCL` 新建、绝不覆盖，原会话零改动（`control/fork_write`）。按 sid 找那份会话文件只有一份实现，两处共用。装别名块、skill、MCP 是用户点名的写，别名块只动 BEGIN / END 块内。

**为什么**：用户对「数据源就是我自己的命令痕迹」的认知不能破；写是必要时的可选副作用，就得是显式的、可见的（「文件与数据」页逐条列出）。

### 起子进程只有一个出口

monitor 起子进程一律经 `spawn_managed.rs`，三个策略都是必填参数、都没有 `Default`：控制台（`ConsolePolicy`：`Hidden` · `NewVisible` · `Inherit`）· 生命周期（`Lifetime`：`JobKillOnClose` · `Detached`）· stderr 去向（`StderrSink`：`ToLog` · `Null` · `Inherit` · `Captured`）。还自造 `Command` 的地方逐处登记。给用户开真终端那一处刻意是 `NewVisible`。

**为什么**：Windows 上 GUI 进程起一个控制台程序而不给 flag，系统会新配一个带窗口的控制台——用户看到就会关，关掉就杀死子进程（退出码 `0xC000013A`）。分进程之后，原来免费的东西都要显式管：谁杀谁、控制台策略、错误怎么跨进程传、两边对版、起不起得来。三个必填参数让坏默认值无法被表达；子进程的 stderr 接进 monitor 日志，死亡码说人话（「被控制台事件杀死」而不是裸退出码）。

### 成批交付

重放按块投递，一次 Tauri 事件里一串格，界面推进同一条队列走批量调度。

**为什么**：每次 emit 都有序列化与派发开销，逐条交付几千行时主线程累计阻塞明显，启动可见卡顿。

### 视口外不渲染：骨架 ＋ 估高

- 收起的 tab 整条流带 `content-visibility: hidden`（跳过样式 · 布局 · 绘制）；流里的行不挂 `content-visibility`。没建卡的行由骨架占位顶住，占位高由 `height-estimate.ts` 估（第一级按后端索引的料 × 列宽，第二级正文交 Worker 用 pretext 排），估值只是占位、建了卡就是真高。估高路径绝不许抛，失败就降级。
- 拿得到会话索引的 tab 与历史查看器接上 `SkeletonView`（`skeleton-view.ts`）：没物化的 seq 区间由占位顶住，一接上滚动条就是全会话的；每次滚动只物化与视口相交的那一段，正文按偏移向那台后端取回，取回途中占位留着高度；离视口超过几屏的已建卡按轮与回答的开头切段交回占位（真高先量进账本，总高不变），tab 收起时只留视口那一截。
- 没接骨架的 tab 由 `TailWindow`（`live-window.ts`）收纳：只物化尾部，更老的记录只进账本不建卡，滚到顶部附近再按批补。

**为什么**：建卡（照树排正文 · 公式 · 高亮上色）是重放期最大的成本；不建看不见的卡，上万条记录的会话也能秒开。

### 每个窗口一个入口

`index.html` · `settings.html` · `viewer.html` · `terminal.html` 各有自己的入口（`entry-main.ts` · `entry-settings.ts` · `entry-viewer.ts` · `entry-terminal.ts`；名单只在 `vite.config.ts` 的 `input`）。终端窗只装终端面部件，一个终端一扇（`lib.rs::open_terminal_in_new_window`）。设置窗的模块图里没有高亮、数学排版与 tab 管理；设置窗关窗是隐藏、复用时重跑取值，主窗销毁时连带销毁它（`lib.rs::windows_to_destroy_after`）。独立只读窗口复用 `TabManager` 过滤到那个会话，订一条 `session-lines/<sid>`，不发 `frontend-ready`。

**为什么**：webview 之间的 JS realm 互不共享，一个入口顶层同步 import 了全部视图，运行期分派到哪一支都要把整张模块图执行一遍——修法只有多入口。viewer 不另写渲染器：再写一套就会与主管线漂移。

### 账号：隔离又同步

一个账号 ＝ 一个 `CLAUDE_CONFIG_DIR`：各自一份登录凭据，两个号可以同时跑、互不踢；skill、记忆、历史、设置经符号链接共享同一份（由后端 `accounts/manage/` 建立和维护）。用户级 MCP 的定义与 MCP 登录在各号之间同步（同一个开关）：定义走三方对照（`mcp_share`）；登录（各号凭据文件里 `mcpOAuth` 那一节）任一号一登录或一续期就把最新那一份写进所有号、在一个号里退出则全部撤（`mcp_logins`），写经订阅号凭据的窄句柄、在那一家续这一条的锁与整份写锁里重读比对、只换那一条（`oauth/store::rewrite`，续期写回也只经它；续期写回碰上那一家正在存盘 ⇒ 新令牌先在内存里照用，写锁放开的文件事件来了再写回，有总期限，`oauth/writeback`）。账号分订阅号与 API 号；API 号的 key 只留在它所在的那台机器，经那台的中转注入，不进命令行、不进环境变量。界面只交意图：建库 · 添加 · 删除 · 设默认 · 修复 · 回滚由后端执行，每次改动前先备份；在 app 里登录（一个订阅号 · 一个号里的一个 MCP 服务器，`accounts/sign_in.rs`）：后端在后台起那一家的官方登录子命令（MCP 那一种要终端，起在伪终端里，`platform/child.rs`），只把登录链接交给界面、把粘回来的码或回跳地址写进它的 stdin，令牌由 agent 自己换、自己写；在一个号里登了 MCP，经上面那条同步到所有号。终端窗口只留在「⋯」里当逃生口。

换号重启直接结束旧会话再 resume 同一个 sid；compact 失败不阻断，kill 失败必须中止——绝不在旧进程还活着时续 resume，否则新旧两个进程抢同一份会话。选不了原账号时不静默换号，拒绝并给出「用当前账号」的显式选择。不重启的换号在中转那一发里换凭据（§3.3），进程不知道。

### 按控制台认窗口（Windows）

点 ↗ 时沿进程链每一级借它的控制台问一句：`AttachConsole` → `GetConsoleWindow` → 那个窗口的属主。借控制台交给本二进制的一次性小助手（隐藏子命令 `--ccm-console`，
`platform/console.rs::helper_main`）：挂控制台是整个进程的状态，monitor 自己挂着控制台时恒被拒（开发构建是控制台程序），小助手先摘掉自己的再借；monitor 一次 ↗ 起它一趟问整条链（`console_looks`）。
Windows Terminal 里每个标签的伪控制台窗口的属主就是承载它的那个终端窗口（拖到别的窗口时由 Windows Terminal 改挂）；经典控制台就是控制台窗口自己；看不见的不算。

**为什么不按进程找窗口**：Windows Terminal 一个进程开几个窗口，按进程只分得出「这个程序有两个窗口」。**为什么不靠接入块登记**：登记要用户装 PowerShell 接入块、
还要那个标签当时在前台、标题没被别人改，cc-monitor 自己从标签栏起的会话（命令里 ssh 用全路径，不带窗口标签）一样落空。控制台的属主由 Windows Terminal 自己维护，
谁起的、装没装接入块都一样认得准。

**切到那个标签页**：Windows Terminal 没有从外部选中别人标签的接口。小助手借那个会话的控制台挂一个记号标题（`ccm-front-` ＋ 8 位），
UI Automation 在那个窗口的标签页里找名字带记号的那个、选中，原标题写回（`bind.rs::pick_tab`，Win11 虚拟机上整趟 100–400 ms）。
标签名不随程序标题变化（手动改过名 · 设置了「禁止更改标题」）、读不到标签页、终端提权时只切窗口，照实说为什么。
「切过去了」要核过前台：系统答应了、前台也确实是它才算（系统答应了，前台也可能没换）。

### 日志：tracing 在 Builder 之前初始化

`logging::init` 必须在 `tauri::Builder::default()` 之前调用（全局 dispatcher 只能装一次）：文件层按天滚动、非阻塞写；`EnvFilter` 可热改级别，不重启就生效；日志行不上屏：要让用户知道的出错只走 `ui_error::tell`（照文案键取出的那句话 ＋ 复制详情 ＋ 能重新连接的那一台，事件 `monitor-error`，出口由 `logging.rs::install_error_emitter` 装上，限流防风暴），界面照那一句弹提示；其余 ERROR 只进日志。日志目录建不出来就退化成只写 stdout，monitor 照样起。后端子进程的 stderr 接进 monitor 的滚动日志，脱离起的后端写自己那份日志。

**为什么**：release 版是 GUI 子系统，没有 stderr；日志不落盘，一条解析失败的 warn 就没人看见。

### bring_monitor_to_front 三层 hack

用户在终端里敲回车、monitor 自动跟到那个 tab 并可选拉到前台时，monitor 不是前台进程，直接 `SetForegroundWindow` 会被 Windows 拒绝（防偷焦点）。`lib.rs::bring_monitor_to_front` 叠三层：

1. `keybd_event(VK_MENU)` 模拟一次 Alt，让系统视本进程为「刚有用户输入」；
2. `AttachThreadInput` 附加到前台线程的输入队列，借它的拉前权限；
3. `SetWindowPos(TOPMOST → NOTOPMOST)` 强制拉到 Z 序顶部，前两层都失败时至少视觉上浮顶。

单层在 Win10 1903+ 上都不够，三层叠加才稳。

---

## 6. 刻意不做的

- **按系统前台窗口切 tab**：Windows Terminal 一个进程多个窗口、多个 tab，前台窗口只拿得到 WT 主进程的把手，分不出是哪个 tab。改为看 jsonl：用户在 claude 里敲回车，claude 写一行 `type=user`，monitor 切到那个 tab（INVARIANTS §20）。
- **子运行的记录走主会话的行**：子运行（子 agent）的记录数量大，全量推会把重放缓冲撑大数倍、还会混进主时间线。那台后端照样盯着它们
  （与主记录同一条文件事件管线），只出成品：运行表帧 `session_runs`（列在 agent 面板里，不进主 tab 的消息流）；点面板那一行 / 派出它的那张卡的卡头
  开它自己的窗口（agent 窗口，查看窗那个入口带 `run=`），窗口里才按运行读它的记录（帧命令 `history-run`），运行表一变就续读。流那一侧由后端归位、拼成活卡（`live` 帧带 `run`，`observe/live.rs`），子运行的卡不上主 tab。
- **从 agent 的祖先链猜终端窗口**：explorer 起 PowerShell ＋ WT 接管控制台的常见架构下，agent 的祖先链与 WT 窗口完全脱节，启发式在主流环境下都不可靠。本机改为点 ↗ 那一刻沿 agent 进程往上，每一级问它的控制台显示在哪个窗口（Windows）。远端会话从此刻连着它的终端出发：那台读出那个终端的 `SSH_CONNECTION`（在 tmux 里就问 tmux 此刻哪些客户端连着），本机后端按这四元组在连接表里找到这台电脑上开着那条连接的进程，往上数父进程到 `explorer.exe` 为止，monitor 沿链每一级先问它的控制台显示在哪个窗口，再取第一个有可见窗口的进程。链从连接的拥有者起、不从 agent 起；找不到就照实说原因（在 tmux 后台没人连着 · 不在这台电脑上 · 经跳板或端口转换对不上 · 没有窗口或不止一个）。
- **换掉 webview**：这个 app 的核心是渲染会话记录（Markdown · 代码高亮 · LaTeX · 可折叠工具卡 · 流式追加 · 上万条记录的虚拟化），正是 HTML 最擅长、原生 GUI 工具箱最不擅长的那一类。文件窗口不渲染会话记录，所以它是原生（egui）的。

---

## 7. 判据与门禁的分层

**判据**是 `tests/` 下的测试：单测、登记表（`*_registry` · `*_guard` · `*_ledger`，从盘上全集派生人群、默认拒绝，INVARIANTS §46）、金样（`tests/__fixtures__/`）、e2e 套件（`tests/e2e/`）。Rust 判据经 `#[path]` 挂进各自的 crate，跟那棵树的单测一起跑。

**入口**（写的时候只跑改到的那几块 · 交回前 `quick-check.sh` · 推候选分支前 `gate-affected.sh --trust-ci` · 打发版标签前 `gate-affected.sh --full`）各跑什么、什么时候跑，只写在 [`tests/scripts/README.md`](../../tests/scripts/README.md)；`gate.sh` 是格的唯一名单。

- 门禁、挑格、推送这几份脚本自己也有判据（`tests/backend/flow_scripts_guard.rs`）。
- 新加一条判据之前先问编译器挡不挡得住：类型 · `clippy.toml` 的 `disallowed-methods`（后端，`Cargo.toml` 里定成 deny）· `eslint.config.js` 的 `no-restricted-syntax`（界面）能挡的，就不写扫源码文字的判据。
- 新加的判据在文件头（或那条测试的头注）写一句**什么时候删它**：它防的那件事改由类型 / 结构挡住时 · 它的登记表 / 豁免表数到 0 时（连表带那几条只判表的断言一起删，主断言留着、改成不认例外）· 它说的那件事整个撤了时。写不出删除条件的，多半是在给一次事故叠一层，先想有没有结构上的挡法。

---

## 8. 入门读图

- 整体：本篇 §0 ＋ §1
- 一件事该放在哪一层：本篇 §2
- 插件 · 开发调度 · 收场：本篇 §2.11 · §2.12 · §2.13
- 跨台写命令（写法 · 结局三态 · 结局簿）：本篇 §3.2
- 生成物与谁来重打：本篇 §3.7
- 全仓的规矩：[INVARIANTS.md](INVARIANTS.md) §50
- 某个子系统谁调谁：本篇 §3
- 加 jsonl 记录类型、加帧命令、加设置项 / 快捷键：[CONTRIBUTING.md](CONTRIBUTING.md)
- 改跨进程文件或帧协议：[IPC-PROTOCOL.md](IPC-PROTOCOL.md)
- 改某个具体模块：对应目录的 README
