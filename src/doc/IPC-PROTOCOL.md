# 跨进程协议

本文档涵盖两部分：**后端的线上协议**（monitor 与第二个前端都按它连接后端）与**本机进程之间交换的文件**（PowerShell 窗口绑定 · 设置 · 历史注解）。

本页只写与具体命令无关的总述。每种帧、每个子命令的逐字段结构与命令目录见 **[IPC-COMMANDS.md](IPC-COMMANDS.md)**；每条命令的逐字段结构见其所属功能的
**[`src/shared/ccm/<功能>.md`](../shared/ccm/)**。这些文档都由代码生成
（`tests/backend/protocol_doc_gen.rs`，测试断言「重新生成的内容 == 仓库中的文件」）；修改帧字段或命令登记后该测试失败，
新生成的文件写入 `.build/golden/`，核对无误后运行 `bash tests/scripts/bless-golden.sh` 复制回仓库。

## 1. 载体

| 载体 | 使用方 | 连接方式 |
|---|---|---|
| stdio | 本机：Windows 上由 monitor 管理的子进程（管道） | `ccm -- --stream …`：后端写 stdout、读 stdin。脱离父进程启动的守护进程（monitor 在 Linux 上启动它 · `--resident-ensure`）也用这条命令启动，但只在下一行的套接字上通信 |
| 守护进程套接字 | 本机守护进程 · 远程守护进程（本机后端通过连接池中的 SSH 连接在远程机器上运行 `ccm -- --resident-attach` 小型中继，双向原样转发） | Unix 套接字 `<数据目录>/run/backend.sock`（数据目录默认为 `~/.cc-monitor`，隔离运行时为 `CCM_DATA_DIR`；目录仅本人可访问，接受连接时核对对端 uid，不使用密钥）；连接后先发送一行 `{"attach":true}`（可带 `"tz"` · `"mine"` · `"deflate"` · `"watch"` · `"folded"` · `"probe"` · `"via_attach"`，见 §2；其他键一律视为 malformed；无需等待 hello，hello 在分流之前写出），然后读取 hello 与响应：`{"attach":"ok"}`（带了 `mine` ⇒ 多一个字段 `"relation":"same"|"older"|"newer"|"incomparable"`，表示该机器相对 `mine` 的新旧，比较键为 `BUILD_ID`；带了 `"deflate":true` ⇒ 多一个字段 `"deflate":true`，此后该机器写出的字节整体是一个 raw deflate 流，每帧 full flush（帧之间无回引），客户端到该机器的方向不压缩；远程连接都启用，本机连接不启用）或 `{"attach":"refused","reason":"malformed-attach"}`（不识别这种格式的是更早的版本：桌面端视为旧版本，安装新版本后重连；手机端去掉 `deflate` 重连一次，连上后不压缩）；中继找不到或无法连接该机器的守护进程时，第一行就是 `{"attach":"refused","reason":"absent"|"unreachable"}`；每台机器一个 watcher（会话表 · 记录读取器 · 运行记录各一份，记录每台机器只预读一次），每条连接各有一份投影（出方向通道 · 订阅列表 · 丢帧计数）/ 入方向 / writer |
| 一次性 exec | CLI 子命令（脚本 · skill · 第二个前端的查询） | `ccm -- --子命令 …`，执行完即退出，不进入流 |

**流连接**（与 attach 行共用同一个守护进程套接字、同一处分流；结构见 `cmd_wire::attach::FlowLine` · `FlowReply`）：连接后发送一行 `{"flow":true,"origin":"<目标机器；本机为 <local>>","op":"<操作名>","args":…}`
（`op` 是登记处各插件在 `flows` 中登记的操作，`args` 是该操作自己的结构），对端响应一行：`"opened"` ⇒ 此后这条连接即为该流的原始字节，任一端关闭即整条关闭；
`{"refused":{code, said, detail, data?}}` ⇒ 本次失败，随后关闭。

后端二进制名为 `ccm`（`~/.cc-monitor/bin/ccm`）：不带参数时启动会话；开头的 `--` 之后的参数才由后端处理（`<传给 claude 的参数…> -- <ccm 自己的参数…>`）。

**线约束**：帧有两种格式 —— `<JSON>\n`，或 `<n> <JSON>\n` 后紧跟 n 字节原始数据体（n 为十进制，后跟一个空格；文件内容即 `files-read-chunk` 的响应与 `files-stage-chunk` 的请求参数以这种格式传输，不放进 JSON）。帧中的 JSON 恰好是一个 UTF-8 对象，总以 `{` 开头（两种格式不会混淆），对象内没有未转义的 `\n` / `\r`。帧以 `kind` 作为标签（snake_case）。编码与解析只在 `src/comms/resident-client/line.rs` 一处实现。

## 2. 建立流：时区与投影声明

一条流的内容只由两项决定：查看端的时区，与这条流的投影声明。没有其他建立流的选项。
流总是这样推送：**不重放历史**（各文件从当前行数开始只跟踪新行；`[0, 当前)` 由客户端通过索引 / 尾段另行获取：`history-index` · `history-tail` · `history-read`）；
**后台会话照常通知**（`session_added.background: true`，是否显示为标签页由客户端决定）；`session_added` 带 `pid`；`line` 不带原文（两个前端都读取视图模型 `record`）。

| 载体 | 传递方式 |
|---|---|
| stdio（CLI 方式） | `ccm -- --stream [--tz <IANA 名>] [--view <声明>]`。`--stream` 是显式声明流模式的参数；`--view` 的值同 §8 的投影声明参数（JSON 原文或 base64）。声明无法识别 ⇒ 不建立流：stderr 输出一行失败信封（`bad_args`），退出码 2 |
| 守护进程连接 | attach 行 `{"attach":true,"tz":"Asia/Shanghai","mine":"<BUILD_ID>","deflate":true,"watch":["<sid>",…],"folded":true}`：各字段均可省略；`deflate` 见上表「守护进程套接字」；`watch` 只带正在查看的会话 id（即 `stream-watch` 请求参数的 `sids`），这条流从第一帧起按它推送，`branch` · `kept` 在连接后通过 `stream-watch` 上报；`folded` 见 §5 第 7 条；`probe: true` ＝ 只查询新旧、不订阅流（该机器按 `mine` 发完响应后即关闭连接，不作为流客户端）；`via_attach: true` ＝ 这条连接经小型中继（`--resident-attach`）接入、来自其他机器：小型中继如实设置该字段（客户端自己是否填写都一样），该机器据此拒绝仅限本机的命令（`local_only`），在本机直连套接字的进程不带此字段；不识别 `probe` · `via_attach` 的是更早的版本，会以 malformed 拒绝；其他键 ⇒ `{"attach":"refused","reason":"malformed-attach"}` |

- **`tz`**：这条流**推送**的时刻文本（`line.record.timeText` · `session_runs.runs[].startedText`）按它格式化。缺省或无法识别 ⇒ UTC。见 §4「时刻按哪个时区」。
- **`view`**（仅 CLI 方式）：与请求信封的 `view` 使用同一套词汇、同一处解析（§4）；只能选择推送帧中携带的视图模型：`record`（`line.record`）· `session_added` · `session_status` · `session_left`（整帧就是该视图模型，`kind` 不受裁剪）。
  选择其他视图模型 ⇒ 视为无法识别。缺省 ＝ 全量。响应不受它影响（每个响应按各自的请求信封）。
- **`mine`**（仅守护进程连接）：客户端当前版本的 `BUILD_ID`；响应中的 `relation` 字段由它计算，客户端无需另行查询新旧。
- **`watch`**（仅守护进程连接）：订阅列表，会话 id 数组（即 `stream-watch` 请求参数的 `sids`；`branch` · `kept` 不在这一行，连接后通过 `stream-watch` 上报，见下一节）；该机器在连接建立时即按它设定这条连接的订阅列表，通知之后的运行表 · 行 · 实时卡片只推送列表内的会话；之后通过 `stream-watch` 上报的 `branch` 中的会话随即补发主线外列表。缺省 ＝ 订阅全部（适用于不上报订阅列表的载体）。

### 流只推送订阅的会话

一条流当前订阅的会话（全量替换）：守护进程连接在 attach 行的 `watch` 中带上会话 id，从第一帧起生效（`branch` · `kept` 在连接后通过 `stream-watch` 上报）；之后变化时用 `stream-watch {sids, branch, kept}` 上报（格式相同）；stdio 载体没有 attach 行，连接后上报一次（上报之前 ＝ 订阅全部）。客户端的订阅列表初始为空（尚无人查看 ＝ 不订阅任何会话），每台机器一个订阅管理器（`resident-client` 的 `watch::Desk`）负责上报、重新上报与 `from[]`，桌面端与手机端共用同一份实现。未订阅的会话，其 `line` · `session_runs` · `session_branch` · 实时卡片不推送到这条流（后端照常读取与计数，行号保持连续）；通知 · 状态 · 去向 · 文件重读 / 文件消失 · `changed` 照常推送，需要建卡片的行数由 `session_unread` 携带该机器生成的一句文案（没有未读 ⇒ 不带）。`session_branch` 需要单独订阅：只推送 `branch` 中列出的会话（`[{sid, path?, at, sum?}]`，回传客户端已有的条数与摘要），后端据此只补发缺失的部分；未列出的会话不推送任何 `session_branch` 帧（两端为每个订阅会话各提交一项；客户端本地没有数据时从头全量接收）。`kept`（可省略）：客户端保留了记录、需要该机器说明去向的会话 id（桌面端 ＝ 重放缓存中有该机器的行的会话）；该机器的会话列表已推送完毕、会话表中没有该会话（不在运行 · 不可重连 · 不在等待判定）⇒ 只给这条连接发一帧 `session_left`（`face.life` 为已结束）（列表尚未推送完毕 ⇒ 在发出 `sessions_replayed` 时响应，排在它之后），每个会话只响应一次。「已结束」只由该机器判定，客户端不自行推断。
响应中的 `from[]` 为新加入订阅列表的会话的每份记录给出一项 `{sid, path, seq}`：这条流从第 `seq` 行起推送该记录，`[0, seq)` 由客户端按索引补齐（`history-index` 从上次的末尾继续）；同时补发一帧全量的运行表与主线外列表。两段合起来不重复也不遗漏（重叠处按 `(sid, seq)` 去重）。

桌面端（monitor）：每台机器的订阅列表 ＝ 主窗口当前标签页 ∪ 已打开的查看窗口所跟随的会话；列表变化、或该机器换了一条新连接（新连接 ＝ 尚未上报），就在该机器的长连接上重新上报一次（`src/frontend/shell/src/stream_watch.rs`）。主窗口上报之前，所有机器都不上报（订阅全部）。
`from[]` 原样进入会话流（`watch` 字段，没有 credit 也照常传递）：标签页与查看窗口补齐 `[已有, seq)`（缺得不多时按行号取到 `seq`；缺得多 ⇒ 标签页全量重来，只取 `seq` 之前的一段尾部，更早的内容在向上滚动时再取）；桌面端宿主进程的重放缓存在同一时刻修补为连续的一段（F5 重放不出现空洞）。

## 3. hello：先读取，再发送命令

连接后后端先发送一帧 `hello`，**客户端读到它之前不得写入命令**（后端的 reader 需要一个只有 flush 过 hello 之后才能获得的凭证才能启动）。各字段分别负责：

- `commands` —— 后端接受的入方向命令；不在其中的命令客户端**不发送**。缺省 ＝ 该后端不读取 stdin。
- `unavailable` —— 能接受、但**在该机器上无法执行**的命令及原因码（如没有 tmux ⇒ `no_tmux`）；每项带本机后端生成的禁用提示 `said`，界面原样显示。缺省 ＝ 不确定，照常发送、以响应为准；列出的 ＝ 不显示对应按钮。它只是提示，后端自身绝不据此拒绝命令（同一帧会被该进程之后的连接共用，数据可能已经过时）。
- `shapes` —— 每条 typed 命令的结构指纹（请求参数 · 响应 · 码 · 是否可取消的合并结果）；与客户端编译时内置的那份不一致的命令不发送。是否可取消，客户端只看自己内置的那份（指纹一致 ⇒ 两边一致）。
- `frames` —— 每种帧（`hello` 除外）的结构指纹；不一致的帧类型客户端不解析，并提示一次该机器的后端版本不同，其余照常。
- `features` —— 该机器编译进来的每个插件当前是否启用；两端据此显示入口（停用插件登记的命令也不在 `commands` 中）。

`build_id` 是这份二进制的标识；monitor 据此判断远程后端是否需要更换。`version` 是这份二进制所属的版本（仓库根目录的 `package.json`），本机后端据此在机器页显示该机器的版本号（缺省 ⇒ 无法显示）。`host_env` 回显启动它的宿主进程传入的环境变量（monitor 据此拒绝连接属于其他数据目录的后端）。

## 4. 入方向：请求 · 响应 · 取消

```text
→ {"id":"<不透明字符串>","cmd":"<命令名>","args":{…},"within_ms":10000,"tz":"Asia/Shanghai","view":{…},"machine":"<目标机器>","called":"<本端对它的称呼>"}   每行一个请求；args 省略 ＝ null；within_ms · tz · view · machine · called 可省略
← {"kind":"reply","id":"…","ok":true,"data":{…}}                              无返回值时没有 data
← {"kind":"reply","id":"…","ok":false,"code":"…","said":"…","detail":"…"}  少数码另带 data（结构见各命令）
→ {"id":"…","cmd":"cancel","args":{"target":"<要取消的 id>"}}
← {"kind":"cancelled","id":"<被取消的 id>"}
```

- **`id`** 由客户端分配，后端只回显（不解析、不校验）。monitor 的分配方式是 `<连接 nonce>-<单调序号>`，重连后不会冲突。同一个 `id` 的命令仍在运行 ⇒ `duplicate_id`。
- **`within_ms`**：发起方愿意等待的时长。后端从收到这一行起扣除 2 秒余量换算成截止时刻，阻塞类命令中设有总期限的各处都收紧到该时刻（到期返回 `child_timed_out`，见 §8「期限」一条）。不是正整数 ⇒ 视为未提供。
- **`called`**：发送这一行的一端如何称呼响应它的机器（即客户端登记的名字：远程机器是机器表中的名字，本机是「本机」一词）。会话事实中的位置那一句（`whereLine`「<目录> · <机器>」）按它填写；
  缺省或不是非空字符串 ⇒ 视为未提供，那一句只写目录、不编造名字。带 `machine` 的请求不带它：转发的那一跳由本后端连接该机器的客户端带上自己的称呼。
- **`machine`**：这次请求的目标机器（机器表中的名字）。缺省 · `null` · 空字符串 ＝ 请求本后端自身；给出时 ⇒ 本后端不自己响应，经它持有的该机器守护进程连接原样转发
  （命令 · 请求参数 · `view` 传给该机器，该机器的响应 · 码 · 原始错误信息 · `data` 原样返回，`control/feeds.rs::forward`）；名字无法识别（不是 `"<local>"`、本后端的机器表中也没有）⇒ `unknown_machine`（未发出，错误文案点出所写的名字并列出可选的名字）；
  机器表中有、但与该机器没有运行中的连接 · 期限内未连上 ⇒ `unreachable`（未发出）；请求已写出后连接断开 · 等待响应超时 ⇒ `unsure`（不确定该机器是否已执行：不视为失败、不视为离线，按幂等键向该机器查询 `outcome` 或直接读取该机器上的数据，不自动重发动作）。取消按本连接的 `id` 进行，转发出去的请求随之取消。
- **写入语义：能否自动重发**（每条命令在其登记行上声明，`wire::spec::Write`；协议参考中每条都标注为「写入语义：…」）：只读与幂等（执行两次 ＝ 执行一次）可安全重试，结果不明时可以直接重发；
  条件写入（请求参数带所属机器发出的版本字段）重发时版本不符返回 `stale` 一类的码，应重新读取后再写；带幂等键（请求参数带发起方生成的幂等键字段）的命令以同一幂等键重发时返回首次执行的结果，结果不明时按幂等键查询 `outcome`；
  动作类命令不允许任何一端自动重发，界面不提供「再点一次即重试」。
- **`view`**：调用方的投影声明 —— 需要哪些字段、不需要哪些字段（缺省 ＝ 全量）。词汇有两个（`faces/project.rs::WORDS`）：`cells: {<视图模型>: [<路径>…]}` 只要这些字段（连同通往它们的各层）·
  `omit: {<视图模型>: [<路径>…]}` 不要这些字段；同一视图模型两者都给 ⇒ 先选取再排除。视图模型名与路径以字段目录为准（金样 `tests/__fixtures__/cells-catalog.golden.json`）：`a.b` 嵌套 · `a[]` 列表的每一项 ·
  `a.*` 以 id 为键的映射的每一项 · `a[k=v]` 列表中按判别字段选出的变体 · `a{k=v}` 非列表的变体（根上写 `{k=v}`）；**不写选择条件 ＝ 所有变体都适用**
  （`blocks[type=tool_use].input` 同时作用于 `said` 与 `reply` 两类记录的 `blocks`）。指向某字段的上一层 ＝ 整个上一层；以 `a[]` / `a.*` 结尾 ＝ 整个 `a` 字段；
  被排除的字段是**删除**，不是置空。无法识别的词 · 视图模型 · 字段（在透传的不透明对象内部再选字段也算）· 或选择了这条命令不输出的视图模型 ⇒ 执行之前即返回 `bad_args`，
  无法识别之处写进 `detail`。哪些命令输出视图模型、接受 `view`、视图模型位于响应的哪个位置，只在各命令的登记行上声明（`.places(..)`）；协议参考中该命令注明接受 `view` 及视图模型的位置；
  其他命令带 `view` 一律 `bad_args`。
  投影只表示「这一次不发送」：视图模型与字段目录（包括冻结的部分）不受影响。
- **`tz`（时刻按哪个时区）**：查看端（桌面 · 手机）的时区，IANA 名。响应中格式化为文本的时刻（`…Text` · `timeText` · `tsText` · `startText` · `mtime_text` · 今天 / 昨天那几个字段）**一律按它格式化**，不按响应方后端自身的时钟；远程那一跳（本机代查看者请求另一台机器）返回的原始时刻也由本机按它格式化。
  不是字符串 · 时区库中没有该名称 · 未提供 ⇒ **按 UTC 格式化**（不拒绝），但视为查看端无法给出自己的时区：需要查看端时区名的地方不冒充为 `UTC`
  （`rotation-view` 中「时区不明」那一条不带 `zone`，文案中如实说明）。`local` ＝ 查看者就在响应方所在的机器上：按本机系统时钟，需要时区名时给出本机系统的时区名（无法给出时同上）。代查看者请求其他机器时，转发计算得到的时区（未指定 ⇒ 明确传 `UTC`）。偏移按**该时刻**计算（夏令时随该时刻而定，冬天查看夏天的记录同样正确）；时区库随后端二进制分发，各平台一致。
  为什么用 IANA 名而不是偏移：偏移只对「此刻」准确，历史页 · 记录中的时刻一旦跨越夏令时就差一小时；查看端本来就能给出自己的时区名（`Intl` · `ZoneId` · 系统设置），传名称不增加额外负担。
  原始时刻（`at` · `resetsAt` · `tsMs` · `mtime_secs` …）仍是数值，需要随时间更新的「已过去多久」由前端按当前时刻自行计算（见 §7 的时长约定）。
  复制详情（`detail`）中的时刻行同样按它格式化，并带偏移（`2026-10-10 04:30:15 +08:00`，可与任何机器的日志对照）：详情在内部拼装时先留占位，输出时填入（流的 writer 按这条连接查看端的时区 · CLI 按 `--tz`）。
  轮换策略的分时段按**策略文件头中的时区**判断（`tz`，IANA 名；初始生成 · 升级时写入该机器的本地时区，取不到时标记 `tzUnknown`、按 UTC 判断），与此刻是否有人查看无关。请求信封的 `tz` 只影响响应中时刻的文本。
- **期限由发起方给出**：请求信封带 `within_ms`，后端据此换算成截止时刻，设有总期限的命令到期返回 `child_timed_out`（见上面 `within_ms` 一条）；带 `machine` 转发给其他机器的请求按同一截止时刻等待该机器，
  发起方未带期限时，转发那一跳有兜底上限（60 s，`dial/remote_ask.rs` 的 `stream_deadline_of`）。客户端仍需自行计时「写入 ＋ 等待响应」两段，到期即取消（`cancel`），不再等待。
- **取消是一条普通命令**。取消一个不存在的 `id` 也返回 `ok`。阻塞类命令开始执行后不可中断，`cancel` 返回 `not_cancellable`（应继续等待该命令自己的响应），不会返回虚假的 `cancelled`。
  `cancel` 的响应（`ok` · `cancelled` · `not_cancellable`）一律不等待通道：响应通道满时直接丢弃（避免背压阻塞读循环），客户端到自己的期限就结束该请求、不再等待。
- **响应走独立的小通道**（`stream/inbound` 的 `REPLY_CHANNEL_CAPACITY` 条），与出方向的实时帧（每条连接按字节设上限）分开：内容帧丢失可以恢复，响应不走可能丢失的通道。writer 以有界方式优先发送响应。
  同样走这条通道的还有几种丢失后会卡住的帧：批量操作的进度，每组一条（`files_batch`：同一机器上的复制 · 删除 · 修改权限，以及两台机器之间的 `transfer-copy`）· 连接测试进度（`probe`）· 终端实时预览的画面与结束帧（`terminal_screen` / `terminal_follow_end`）。
  安装后端的进度不走这条通道：它是 `changed {machine}`（该机器的状态视图模型，可丢失；丢失后重新查询 `machine-read`）。
  终端画面每个订阅最多一帧在途（客户端确认后才推送下一帧）、每条连接最多 8 个订阅，单帧最多 512 KiB，因此不会占满这条通道。
- **信任边界**：单行上限 1 MiB（超出则整行丢弃、返回 `line_too_long`，`id` 尽量从行首最多 4 KiB 中提取）· 无效 JSON 返回 `bad_request` 并继续读取 · 任何失败都不会结束读循环或进程。
- **码分两层**：协议级码（闭集，见 IPC-COMMANDS.md 第 3 节）与具体命令无关，只由入方向层发出；命令自己的码列在各命令之下。客户端收到协议级码 ＝ 客户端代码有误，不要重试。
- **登录失败后的后续操作**：`login-start` · `login-finish` 失败时（`bad_args` 除外）`data` 带 `again`：`paste`（作业仍在，继续粘贴）· `restart`（作业已不存在，重新执行 `login-start`）·
  `none`（重试结果相同）。值由后端按码决定，写在码表对应的行上（`faces/accounts/login_face.rs`）：`not_found` · `unsupported` ⇒ `none`；`failed` · `refused` · `no_job` ⇒ `restart`；
  `bad_paste` · `child_timed_out` ⇒ `paste`。界面按 `again` 显示，不按码推测。
- **失败响应的三个字段**（即传输结构 `cmd_wire::failed::Failed`）：`code` 供程序识别（分支 · 重试判断）；`said` 是给人看的一句（后端按共享文案表 `src/shared/copy/table/` 下的各文件生成，前端原样显示）；
  `detail` 是「复制详情」的几行（时刻 · 机器 · 命令 · 码 · 原始错误信息，排版只在 `copy_core::detail` 实现），下层的原始错误信息只放这里、不放进 `said`。

## 5. 会话流：帧的顺序与续传

1. 连接：`hello` → 每个运行中的会话一帧 `session_added`（通知时带该会话的全量概览 `face`；等待状态只由 `session_status` 携带；后台会话带 `background: true`）→ `sessions_replayed`（列表推送完毕：区分「还没推送完」与「推送完了、其中没有它」）。
   `session_added.agent_kind` 总是携带（agent 类型）；概览中的 `account` 是该会话在账号库中所用的账号（通知时读取会话进程环境中的配置目录判断一次，之后各帧的概览照样携带；无法判断 ⇒ 省略），界面的账号徽标只读它，启动或停止时不再查询。哪些 agent 类型进入流、各自如何做存活检测，由适配层在注册表对应的行上声明（`Adapter::live`：依据 pidfile · 依据写打开 · 无法判断），
   冷读取（`history-facts` 的 `writers` 与「状态不明」的原因 · `history-turns` 中仍在运行的那一轮）查询同一个声明（`accounts_query::session_holders`）：
   - 有 pidfile 的 agent 类型（Claude Code）：运行中的会话 ＝ pidfile 存在且进程存在。
   - 没有 pidfile 的 agent 类型（Codex）：运行中的会话 ＝ **有进程以写方式打开着它的记录文件**（看 `/proc/<pid>/fdinfo` 的打开模式，不看进程名）；
     该进程退出（pidfd）或写完记录后关闭、复核确认已无进程写打开 ⇒ 移除该会话，去向由会话表判定后发送 `session_left`。写打开是操作系统提供的事实，再加上 pidfd 监视，
     与 pidfile 方式属于同一类判定。
     ⚠ 「Codex 运行期间一直打开着这份 rollout」只读过源码（codex-rs 的 rollout 写入任务持有该文件），**没有在真机上实测过**。
     如果不成立（中途关闭文件），后果是漏识别 / 提前移除，不会把已退出的会话识别为运行中。
     只在三种情况下扫描进程表：记录根目录下新建 / 打开了一份尚未识别的记录（按事件批量处理：一次唤醒读到的一批中先打开又关闭的当场抵消，读取方不会触发扫描）·
     启动与重新对齐 · 内核事件队列溢出。已知缺口：一份很大的记录正被读取到一半时恰好赶上那一批，会多扫描一次，但不产生任何帧（不误报）。
     只能在 Linux 上判断；其他平台如实判定为无法判断，这类会话不通知。
2. 内容：每条记录一帧 `line`，带视图模型 `record`（通用记录，见下文「通用记录」一节；省略 ＝ 不进入界面，但仍占行号）、`seq`（在这条流中按文件单调递增）与 `byte_offset`（这一行末尾在文件中的累计字节数）。
   **续传用 `byte_offset`，不用 `seq`**：断线重连后以它为偏移再读取（`history-read`）。
3. 状态：`session_status`（状态灯变化时才发送，天然稀疏；带全量概览 `face`：圆点 · 短名 · 悬停提示 · 状态句 · 排序 · 可执行的操作，当前活动在 `face.life.activity` ＝ `working` · `needs_you` · `idle` · `background_work`（一轮已结束，它在后台启动的命令仍在运行），由后端适配层从该 agent 的进程状态转换而来；没有进程状态文件的 agent 类型按记录中的事件转换（一轮开始 ⇒ `working`，一轮结束 / 中止 ⇒ `idle`），无法转换就不带；一轮运行中时 `face.can.stop` 为 `yes`，停止按钮据此显示）· `session_runs`（子 agent 运行表，全量）· `changed`（该机器的某项数据变了，见下文「`changed` 主题表」）。
4. 离开：只有一帧 `session_left {sid, face}`，去向在 `face.life`（`reconnectable` tmux 会话仍在、可以重新连接 · `ended` 只能 resume，同一个 pidfile 原地换了 sid ⇒ `ended {by}` 带上替代它的会话 · `gone` 记录也已不存在）。由该机器的后端自己判定：通知时就已知不在 tmux 中 ⇒ 立即发送；在 tmux 中 · 无法判断 ⇒ 等移除之后那次 tmux 观测结果返回再发送。
5. 记录文件被改动：`session_file_gone`（文件消失，不误判为结束）· `session_file_reread`（被截短 / 改写、已从头重读；重读的行不逐行推送，帧带重读完成的行数，客户端像收到通知时一样从尾段获取）。两种帧都带后端生成的文案 `said`，两端原样显示，不按 `why` 自行映射。
6. 背压：实时通道满时丢帧，排空后发送一帧 `overflow`，只带该机器生成的文案 `said`（约丢失了几行 · 会话状态已重新对齐 · 两者都有）。`line` 丢失可以从记录文件补齐；会话状态类（`session_added` / `session_status` / `session_left`）与不可丢主题的 `changed` 丢失时，该机器紧接着在同一条连接上全量重新上报一次当前状态（`changed` 再发一帧、不带 body，客户端重新查询），客户端无需判断、无需重连。
7. 其他机器：各机器的守护进程连接由本机后端持有（`control/feeds.rs`），该机器流上的事件原样转发给连接本机后端的每条流连接，使用一种帧 `relayed`：`machine` 指明是哪台机器，`what` 有五种变体 ——`line`（该机器流上的一行原文，字符串；每条连接先收到它的 hello）· `gap`（该机器流上因超长丢了一行，或本端因拥塞丢了一行；补发完紧跟该机器此刻的全量 `seats`）· `ended`（该机器的这条连接已断开，下一条从 hello 开始）· `seats`（本机后端按该机器的会话表折叠好的结果，紧跟折叠进去的那一行；新连接的流在该机器 hello 之后收到一份全量）· `live`（本机后端按该机器的实时卡片表折叠好的一项，替代该机器流上原样的 `live_card`）。本机同理：attach 行带 `folded` 的连接（桌面端宿主进程的那条）在会话帧之后紧跟 `session_seats`（因拥塞丢帧后，在下一帧之前补发一份全量），实时卡片发送 `live_now`、不发送 `live_card`；不带 `folded` 的连接（手机 · 各机器的守护进程连接）照旧接收原始帧。不进入 `overflow`：因拥塞丢帧 ⇒ 这条连接在该机器的下一帧之前先收到该机器的一项 `gap`（丢的是连接断开那一帧 ⇒ 补发 `ended`）。

### `changed` 主题表

「X 变了 ⇒ 重新读取」只有一种帧：`{"kind":"changed","topic":…, "key"?, "rev"?, "body"?}`。`topic` 表示哪一类数据；`key` 表示哪一项；`rev` 表示变成了哪个版本；
`body` 是该数据的小型视图模型（带了就不必重新查询，超过上限则不带）。没有收到 `body` ⇒ 重新执行表中对应的查询（该数据的唯一来源仍是那条查询）。
主题表只定义在后端一处（`wire/topic.rs`）；桌面端宿主进程不识别主题，按 `topic` 原样分发给订阅了 `changed/<topic>` 的界面订阅（负载 ＝ 帧去掉 `kind` / `topic`：`{key?, rev?, body?}`）。

<!-- topic-table:begin -->
| topic | 可丢 | key | rev | body | 重问 |
|---|---|---|---|---|---|
| `accounts` | 否 | — | — | — | `accounts-list` |
| `profiles` | 否 | — | — | — | `profiles-read` |
| `quota` | 是 | — | — | 带（≤ 8192 B） | `quota-read` |
| `rotation` | 是 | 带 | — | — | `rotation-view` |
| `rotation_strategies` | 是 | — | — | 带（≤ 8192 B） | `rotation-strategies` |
| `plan` | 是 | 带 | 带 | 带（≤ 64 B） | `plan-read` |
| `tasks` | 否 | 带 | — | 带（≤ 8192 B） | `tasks-list` |
| `needs` | 否 | 带 | — | — | `sessions-needs` |
| `login` | 否 | 带 | — | 带（≤ 8192 B） | `sessions-needs` |
| `machines` | 是 | — | — | — | `machines-read` |
| `machine` | 是 | 带 | — | 带（≤ 8192 B） | `machine-read` |
| `empty` | 是 | — | — | 带（≤ 1024 B） | `machine-read` |
| `session_hidden` | 否 | 带 | — | 带（≤ 1024 B） | `history-list` |
| `files_dir` | 是 | 带 | — | — | `files-ls` |
| `history_list` | 是 | — | — | — | `history-list` |
| `groups` | 否 | — | — | — | `groups-read` |
| `session_queue` | 否 | 带 | — | 带（≤ 16384 B） | `session-queue-read` |
| `attach` | 是 | 带 | — | 带（≤ 16384 B） | `attach-draft-view` |
| `outbox` | 是 | 带 | — | 带（≤ 65536 B） | `outbox-view` |
| `screens` | 否 | — | — | — | `screen-list` |
| `translate` | 是 | 带 | — | 带（≤ 16384 B） | `translate-want` |
<!-- topic-table:end -->

`key`：`rotation` · `tasks` · `needs` 为会话 id，`plan` 为工作区根目录。`needs`：需手动处理的事项可能变了，进程中只有一个变更信号源（`history/needs_changed.rs`），从 watcher 的出方向发送、不可丢。带 `key` ＝ 该会话（挂起的请求出现 · 撤回 · 已回答 · 「无人回答时自动回答」设置变更 · 该机器报告进入或退出等待 · 会话不再运行），重新查询 `sessions-needs` 与该会话的 `history-facts`；不带 `key` ＝ 会话之外的几项（账号列表变化 · 某账号记录「MCP 需要登录」的文件变化 · 一个登录作业结束 · 令牌续期失败）或计划中待人处理的数量变了，重新查询 `sessions-needs`（会话之外的部分包含在它的全量结果中）。`rev`：`plan` 为新的输出摘要（同 `plan-read` 的 `rev`），与客户端已有的相同 ⇒ 无需查询。
`body`：`plan` 为 `{needs}`（该工作区此刻需手动处理的数量：未认可的、不含 agent 向人提问的那一类，同 `plan-read` 的 `needCount`）；其余带 `body` 的就是「重问」列命令的响应（`tasks` 以 `{sid: key}` 查询、另两项不带参数；`rotation` 不带 body，客户端以 `{target: {sid: key}}` 重新查询 `rotation-view`），由同一个处理器在发帧时实时计算，超过上限或计算失败就不带。
账号列表不带 body（`accounts-list` 需要客户端指定 agent 类型）；配置文件不带（数据量大）。
`login`：一个登录作业自行结束（本机浏览器回调完成登录 · 登录子命令提前退出），`key` 是作业 ID，`body` 是 `{state: "done"}` 或 `{state: "failed", said, detail}`；只推送给发起它（`login-start`）的那条连接。`machines`：本端的机器表被改写（`machines-set` · 格式迁移那一次），重新查询 `machines-read`；monitor 据此对齐远程连接。`machine`：本端连接的某台远程机器的状态变了（连接守护进程的那一轮 · 部署进度 · 「连接该机器」开关），`key` 是该机器的名字，`body` 是该机器的状态视图模型（同 `machine-read` 中对应的字段）；只由本机守护进程推送。
`session_hidden`：该机器某个运行中会话的隐藏状态变了（注解 · 该机器的偏好 `childTab` / `bgTab` · 会话血缘变化后重新判定），`key` 是会话 id，`body` 是 `{hidden}`（该字段为 `{by, said}`，不隐藏 ⇒ `null`；判定只在后端一处，`session_added` · `history-list` 每行 · `sessions-needs` 每行携带的是同一字段），收到即替换，无需重读全量列表；万一没收到，重新查询 `history-list {sid}` 对应的那一行。
`files_dir`：该机器某个正在浏览的目录（列表由 `files-browse` 提交）有变化，`key` 是该目录（UTF-8 ⇒ 路径本身；否则 ⇒ `\0` ＋ 小写十六进制）；正在打开该目录的界面带上客户端已有的标记（`held`）重新查询 `files-ls`，响应只包含变化的行。
`history_list`：该机器的会话列表可能变了（会话新增或离开 · 名称 / 状态变化 · 记录增长 · 注解 · 隐藏规则）；同一个会话在该机器响应下一份列表之前只通知一次（记录增长不会每行一帧），连续几次未被取走也只发一帧。正在查看列表的界面带上客户端已有的标记（`held`）重新查询 `history-list`，响应只包含变化的行；查看的是远程机器的列表时，本机后端带 `fresh` 先同步副本。
`groups`：该机器分组相关的数据变了（该机器各分片中分组的创建 · 重命名 · 解散，该机器的会话加入或退出分组 · 固定状态变化；注解文件重读时由 watcher 判断，只改名称 · 星标不推送；本机后端的各条守护进程连接中有机器连上 · 断开时也推送）；正在查看分组的界面重新查询本机后端的 `groups-read`（它自己向各机器查询后合并）。
`session_queue`：该机器某个会话的输入队列变了（加入 · 撤回 · 已发送 · 标记未送达，由哪一端、哪个进程写入都算；watcher 监视 `~/.cc-monitor/session-queue/`，一批中变化过的每个会话各推送一次）；`key` 是会话 id，`body` 是全量列表（同 `session-queue-read` 查询该会话的响应，由该命令在该机器一侧实时计算）；各端只按这一份显示队列、不各自记录，超过上限或读取失败就不带，重新查询 `session-queue-read`。
`attach`：桌面端某个草稿的附件列表变了（添加 · 移除 · 是否接受的询问已回答 · 发送了一个分块 · 上传完成 · 中断 · 该机器连上后继续传输；整个流程由本机后端按 `attach-draft-put` 提交的列表编排，`control/sessions/record/attach_upload.rs`），走 tap 通道、可丢；`key` 是界面生成的草稿编号，`body` 是本机后端生成的附件列表（同 `attach-draft-view` 的响应）；界面只按这一份显示 chip，超过上限就不带，重新查询 `attach-draft-view`。
`screens`：该机器的屏幕列表可能变了（屏幕目录新增或移除 · 状态信息写入完成 · 接管门在获取或释放持有时改写 `hold/` 中的标记；watcher 监视数据目录的 `screens/`、各屏幕目录及其子目录，一批合并为一帧），走 watcher 的出方向、不可丢；不带 `key` · `rev` · `body`（列表需要尝试加锁才能确定持有者，观测层不触碰屏幕本身），正在查看屏幕列表的界面重新查询 `screen-list`。
`translate`：该机器某个会话的译文变了（一次翻译返回，成功或失败 · `translate-set` · 切换目标语言），走 tap 通道、可丢；`key` 是会话 id，`body` 是 `{on, lang, cells}`（`cells` 只包含这次变化的字段）；超过上限就不带，正在查看该会话的界面带上当前查看的段落重新查询 `translate-want`。
可丢的走 tap 通道（丢失后由下一次变化或重新查询补上），不可丢的走 watcher 的出方向（丢失后该机器就地重新上报时再发一帧）；`login` 走发起它的那条连接的响应通道（不会丢失）。带 `body` 不改变可丢性。

不重放历史 ⇒ 客户端先获取快照（尾部优先：`history-tail`）。通知不等待记录：`session_added` 一经识别即发送，记录在后台预读，读完后发送 `session_primed {sid, path?, lines?}` —— `session_primed.lines` 是该时刻记录的完整行数，该会话的 `line` 从这一行开始推送（此前一帧都不发，`session_runs` · `session_branch` 同理），客户端在收到这一帧时安排获取快照，并用它核对快照是否完整。中途接入的连接先收到一份当前状态：每个运行中的会话一帧 `session_added`（当前值）、已预读完的再加一帧 `session_primed`（行数为此刻已统计的）、运行表 · 可重连的 `session_left`（主线外列表不在其中：上报订阅列表时按 `branch` 给出）· 列表已推送完毕时一帧 `sessions_replayed`。

## 6. 会话归属与身份校验

- **`@ccm_sid`**：tmux 窗格上的会话标记。一个 tmux 会话可包含多个窗格，各自标记各自的 sid；发送输入 / 截屏 / 结束都作用于标记了该 sid 的窗格，身份也按该窗格判断（与当前活动窗格无关）。
- **`@ccm_client`**：会话由谁启动。用户在终端中运行 ccm / 别名启动的写 `ccm`（任何前端都可操作）；某个前端为自身内部用途启动的写该前端的名字（1–32 个 `[a-z0-9-]`）。
  请求可带 `args.client` 声明自己是哪个前端：会话未标记 / 标记为 `ccm` ⇒ 这一项不拦截；标记的就是请求方声明的前端 ⇒ 放行；标记的是其他前端 ⇒ `wrong_owner`（由其他前端启动，此处只能查看）。
  `kill` · `sessions-*` · `session-open`（就地输入的那种形式）· `terminal-input` 共用这一项校验；它用于防止误操作，不是安全边界。
- **破坏性操作的三道校验**：名称精确匹配（`=name:`，不得包含 `:` / `=` / 控制字符）⇒ 名称符合我们生成的格式（`cc-*` / `<X>-cc`）或已标记 `@ccm_sid` ⇒ 只有一个窗口（仅适用于结束会话）。结束的是 `#{session_id}` 句柄，而不是名称。
- **截屏不做身份校验，始终可用**：`terminal-preview` 只读，任何请求方都可以获取（身份校验只管发送输入 / 结束）⇒ `terminals-list` 每行的 `can` 中只有可变的 `input` · `end`，没有 `preview` 字段。
  `terminal-input` 只接受 `terminal` | `sid` · `text` · `enter` · `key` · `seen_screen` · `client`，多出任何字段 ⇒ `bad_args`。
- **终端句柄**：`terminals-list` 每行的 `terminal` 是不透明句柄，前端不拼接、不解析；后端不接受任意 tmux 目标字符串，句柄 / sid 必须先在当时的列表中匹配上才执行操作。
- **发送输入的响应不带画面**：`terminal-input` 返回 `delivered` 时**不带** `screen`（`screen` 只与 `refused` ＋ `screen_changed` 一起返回，是当时的新指纹）。
  需要连续按键时，要么订阅 `terminal-follow`（仅限帧接口），要么每次按键前调用一次 `terminal-preview` 获取新指纹。重新截屏的节奏由前端决定。

## 7. 两个前端共用的冻结字段

桌面端（monitor）与第二个前端（手机端）使用同一个后端。第二个前端按一组字段读取，缺少任何一个就把整帧当作无效帧丢弃 ⇒ 这些字段**冻结**：不允许重命名、删除、更改类型，只允许新增字段；必须修改时两端同步发布。

- 冻结字段只定义在代码中两处：帧与请求信封的那张表（`wire::test_support::SECOND_FRONTEND_READS`）· 字段目录中各视图模型的冻结字段（`faces::cells_catalog::test_support::FROZEN`：整个视图模型 · 仅部分字段）。
  据这两张表生成的清单在 [IPC-COMMANDS.md](IPC-COMMANDS.md) 第 6 节，本页不重复。`line.record` 与 `history-read` 的 `read_row` 整体冻结（通用记录的字段见下文「通用记录」一节），
  `history-page` / `history-lines` / `history-run` 的 `record` 结构相同。新增字段随字段目录金样一起重写（`cells_catalog_tests::the_golden_is_what_the_command_writes`；删除 / 重命名 / 更改类型 / 解除冻结时，重写金样也不能让测试通过）。
- **修改冻结字段必须升级版本号**（与新增子命令相同）：`build_id_guard` 的指纹包含一行冻结字段摘要 ⇒ 冻结字段一变，`BUILD_ID` 就变。第二个前端连接时不逐字段核对：attach 行带上自身版本，该机器在响应中说明相对它的新旧，各条命令能否使用按 hello 中的结构指纹判断。
- 一次性子命令：第二个前端只调用 `--resident-ensure`（可带 `--replace`）· `--resident-attach`，其余都使用守护进程连接上的帧命令。
- 会话是否在后台、此刻在做什么，只看后端判定好的 `background` · `face`；agent 自身的原始状态词不上线。
- 测试：`wire_tests::the_shapes_the_second_frontend_reads_stay_put`（帧那张表，逐字段比对类型）· `cells_catalog_tests::the_golden_is_what_the_command_writes`（字段目录中的冻结字段）· `build_id_guard::tests::adding_a_subcommand_forces_a_build_id_bump`（子命令集合或冻结字段变化 ⇒ 必须升级版本号）· `wire_tests::the_subcommands_the_second_frontend_calls_stay_put`（那两条子命令）。
- 跨语言金样：`tests/__fixtures__/session-stream.golden.jsonl`，每种帧两行（全字段与最少字段），由后端真实的序列化器写出；最少字段中的字段即必填字段。
  终端管理：`tests/__fixtures__/terminals.golden.json`。
- 部署：第二个前端不在重连循环中自行安装。它通过 `--resident-attach` 连接一台机器，attach 响应说明该机器相对自身版本的新旧：比自身旧 ⇒ 照常连接、只发送结构指纹一致的命令、提示该机器需要更新，用户点击［安装］/［更新］后才从安装包内的两份 Linux 后端安装上去（与桌面端共用同一个 `deploy` crate）；桌面端的本机后端在其守护进程连接无法建立或该机器版本不一致时，自行执行 `deploy-install`。Release 资产名（含两个 musl 后端与 `SHA256SUMS-linux.txt`）登记在 [RELEASING.md](RELEASING.md)。

### 通用记录

会话记录中的一行在界面中如何呈现，由该 agent 类型的适配层转换成这种结构（结构定义在 `src/common/cmd-wire/src/sessions/record/mod.rs`，两端共用；Claude 的转换表为 `agents/claudecode/record_of.rs`，Codex 的为 `agents/codex/record.rs`）。
两个前端都只按 `t` 与字段排版，不识别任何 agent 的磁盘格式。每类全字段 ＋ 最少字段的样本：`tests/__fixtures__/record.golden.jsonl`（由后端真实的序列化器写出，由 `record_of_tests` 固定）。Codex 的样本是一份完整的、人工构造的中性 rollout（`tests/__fixtures__/codex-rollout.sample.jsonl`）经读取页面流程生成的 `tests/__fixtures__/record-codex.golden.jsonl`（由 `agents/codex` 的 `record_tests` 固定；界面的 `codex-record.vitest.ts`、手机的 `CodexRecordGoldenTest` 解析同一份）；它的 `function_call` 参数在磁盘上是 `arguments` 这个 JSON 字符串，适配层解析成对象放进 `tool_use.input`（解析失败 ⇒ 原字符串包装成 `{input}`）。

公共字段（每类都有）：

| 字段 | 类型 | 说明 |
|---|---|---|
| `agent` | string | agent 类型（`claude` · `codex` …） |
| `id` | string | 这条记录在本会话中的标识：**不透明字符串**（非空、会话内唯一；主线外列表、分叉、跳转都按它识别），前端不解析、不拼接。agent 的记录自带标识时就用它（Claude 的 `uuid`）；没有时合成「`@<这一行起点的字节偏移>`」 |
| `at` | string? | 记录时刻（ISO-8601 原样）；一轮中途插入的那一句（`said`）为输入时刻 |
| `timeText` | string? | `at` 按查看端时区格式化的 `HH:MM`（界面原样显示、不换算） |
| `t` | string | 类别：`said` · `reply` · `retry` · `title` · `unread` |

各类的字段：

| 类 | 字段 |
|---|---|
| `said`（用户一侧的输入：用户 · 工具结果 · 分派任务 · 其他会话发来的消息 · 通知 …；用户在一轮运行中插入的一句也是它，位于它自己那一行的位置） | `who`（`UserText`：`speaker` 发言者，`kind` 闭集 `human` `slashCommand` `bashInput` `bashOutput` `commandOutput` `taskNotification` `agentMessage` `peerSession` `coordinator` `agentTask` `system` `compactSummary` `interrupt` `toolResult`；`text` 要显示的正文；`pasted?` 粘贴块）· `blocks` · `results?`（工具调用 id ⇒ 结果摘要：`ok` `rejected?` `lines?` `added?` `removed?` `files?` `answer?` `exitCode?` `file?` `patch?`（计算好的行差 `{rows: [{kind: add|del|ctx|head, text, oldNo?, newNo?}], shown, truncated, added, removed, stat}`：按 structuredPatch、带真实行号，最多 32 KiB，不拆分）· `cwd?` |
| `reply`（agent 的回复） | `blocks` · `model?` · `autoReply`（agent 一侧自动写的响应，不建卡片）· `cards?`（工具调用 id ⇒ 卡片类型 `agent` `interactive` `diff` `md` `command`）· `steps?`（工具调用 id ⇒ 过程摘要行：`tool` · `arg?` · `path?` · `note?` · `known`；展开时显示的 `body?`：改动 `{kind: changes, diff: 行差}`（结构同上，按参数的改前改后计算，没有行号；结果带有 `patch` ⇒ 两端改为显示结果中的那份）· 命令 `{kind: command, line}`；可在文件窗口定位的绝对路径 `file?`。界面只按这些字段显示，不读取 `tool_use.input` 的键）· `runs?`（工具调用 id ⇒ 启动的子 agent 运行 `{label, kind?}`）· `error?`（上游最终失败时写入的错误：`status?` HTTP 状态码 · `title` 生成好的卡片标题；错误正文在 `blocks` 中） |
| `retry`（上游失败、将重试） | `text?`（生成好的一行「{原因} · 重试 a/b · {钟面} 起」，按查看端的时区格式化） |
| `title`（会话标题） | `text` · `by`（`agent` 由 agent 命名 · `user` 由用户命名） |
| `unread`（该 agent 类型的这一行无法识别：未知类型 · 已知类型但结构变了） | `why`（闭集 `unknownType` `parseFailed`）· `type`（这一行自带的类型原文，只作标签，前端不据此取文案；没有 ⇒ `null`）· `text`（生成好的一句）· `tone`（总是 `warn`）· `excerpt`（原文截取到 400 字节、按字符边界截断，供［复制详情］使用，前端原样显示、不解析）· `count`（合并了几条：生成记录页面时把相邻、原因与类型都相同的合并为一条；实时 `line` 帧每行一条，总是 1） |

内容块 `blocks[]`（两种 agent 共用的类型，按 `type` 区分）：`prose {doc, more}`（助手正文：后端解析好的块树 ＋ 生成好的「展开 {大小}」字段，两端原样显示）· `text {text, bytes}` · `thinking {text}` · `tool_use {id, name, input}` · `tool_result {for, content: [块], isError, bytes}` · `image {source}`（`bytes` ＝ UTF-8 字节数，结果块为内容各块之和）。

- **过程摘要行的主参数 `steps.*.arg` 为固定单行**：换行与连续空白压缩为一个空格，最多 200 个字符（按字符计，不截断半个字符），截断时以 `…` 结尾；两个前端都不再截断。完整内容仍在 `blocks` 的参数中。
- 需要哪些字段由调用方的投影声明决定（请求信封的 `view`，见 §4）：折叠行只需 `omit: {record: ["blocks", "results.*.patch"]}`；
  正文按需获取（展开工具卡片时再取该行全文）时使用 `omit: {record: ["blocks[type=tool_use].input", "blocks[type=tool_result].content", "results.*.patch"]}`。`line` 不带原文。
- 主线外列表（按 ESC 回退掉的那些记录的 `id`）不在记录上，单独提供：实时帧 `session_branch {sid, path, at, off, sum}` ——「这份记录的列表前 `at` 条不变，其后替换为 `off`」，`sum` ＝ 截至这一帧末尾的摘要（FNV-1a 64，客户端只记录，在 `stream-watch.branch` 中回传）；变化时只发送变化的部分；刚订阅时按回传的数据补发缺失的部分，不一致 · 换了记录 · 这条连接丢过它的帧 ⇒ 从 `at = 0` 开始全量发送，分页拆成多帧连续发送 · 冷读取用 `history-branch`（同样分页）。没有链式结构的 agent 类型总是为空。
- 分页（`history-index` · `-user-inputs` · `-turns` · `-branch`）：一个响应最多 `REPLY_PAGE_BYTES` 字节（单项超出 ⇒ 该页只含这一项）；有下一页 ⇒ `next` 是下一页的续传位置（前三条是字节、`-branch` 是条数），没有 ⇒ `null`；可省略的请求参数 `limit` 限制每页最多几项。写出方向每写完一页响应就先让实时帧发送 ⇒ 分页获取过程中，其他会话的行最多再等待一页。

## 8. CLI 一次性调用

- `ccm -- --子命令 [位置参数…]`。从帧命令派生的子命令（如 `--files-ls`）与流上的同名命令使用同一个处理器，stdout 输出一行响应 JSON。
- **请求参数**（接受 `args` 的命令；一段 JSON，空 ＝ `{}`）有两种传入方式，**二选一**，每条派生子命令都支持，两个修饰参数都可放在**任意位置**：
  - **stdin**：默认读到 EOF；带 `--stdin-line` ⇒ 读到第一个换行即开始处理（供无法关闭 stdin 的调用方使用）。上限 1 MiB（1048576 字节）。
    stdin 已打开、但 1000 ms 内没有收到任何字节 ⇒ 立即返回 `no_input`（不挂起）；收到第一个字节后不再计时。stdin 为 EOF ⇒ 视为 `{}`，缺少的字段由命令自己返回 `bad_args`。
  - **argv**：`--args-b64 <base64 编码的 JSON>`（标准字母表、带填充）。提供它就不读取 stdin（供无法写 stdin 的调用方使用，例如只有 stdout 的执行通道）。
    值上限 131068 字节（编码后，约 96 KiB 的 JSON）。操作系统先有一层限制：Linux 单个参数 ≤ 131072 字节（含结尾 NUL），经 ssh 时整行命令是登录 shell `-c` 的**一个**参数，
    同一上限作用于整行；Windows 整行 ≤ 32767 个字符。超出操作系统限制时后端根本无法启动，调用方看到的是 shell / sshd 层的错误（如 `Argument list too long`），而不是下面的信封 ⇒ 更大的负载请走 stdin。
  - 两者同时给出（`--args-b64` 与 `--stdin-line`）· `--args-b64` 缺值 / 给了两次 · 不接受参数的命令带 `--args-b64` ⇒ `bad_args`；base64 无效 / 解码后不是 UTF-8 / 不是 JSON ⇒ `bad_request`；
    超出上限（两种方式相同）⇒ `args_too_large`，拒绝，不截断。
- **投影声明**：`--view <声明>`（任意位置）与帧接口请求信封的 `view` 同名同义，在同一处解析、同一处拒绝、同一处裁剪（§4）。值以 `{` 开头 ＝ JSON 原文，否则按 base64（标准字母表）解码；
  缺值 · 给了两次 · 无法解码 · 声明无法识别 ⇒ `bad_args`，在读取请求参数之前就拒绝。
- **时区**：`--tz <IANA 名>`（任意位置）与帧接口请求信封的 `tz` 同名同义：响应中格式化为文本的时刻按查看端的时区格式化；缺值 · 无法识别 ⇒ UTC。
  另外支持 `local`：查看者就在响应方所在的机器上 ⇒ 按本机系统时钟（帧接口信封的 `tz` 同样支持）。**未带 `--tz` 时即为 `local`**（一次性命令与 `--stream` 的启动参数相同）：
  argv 只有本机上的进程才能传入（终端中运行的 `ccm -- --<命令> --text`、本机脚本、桌面端宿主进程启动本机后端）；代查看者请求其他机器的那一跳总是传 `--tz <IANA 名>`（查看者在本机时传本机系统的时区名，无法给出时传 `UTC`）。
- **期限**：`--within-ms <毫秒>`（任意位置）与帧接口请求信封的 `within_ms` 同名同义：扣除 2 秒余量换算成截止时刻，设有总期限的命令都收紧到它，到期返回的码与帧接口相同（`child_timed_out`）。
  哪些命令设有总期限、上限是多少，协议参考中逐条注明（「总期限上限 N 秒」）；未注明的命令不设期限，带了期限也不起作用。到期只返回 `child_timed_out` 这一个码，有三个例外不会整体失败：`aliases-read` · `powershell-policy-set` 写入视图模型的 `policy.error`，`ssh-config-import` 返回已解析的部分。
  缺值 · 给了两次 ⇒ `bad_args`；值不是正整数 ⇒ 视为未提供（同帧接口的对应字段）。
- **stderr 是协议通道**：成功 ⇒ stderr 没有任何字节；失败 ⇒ 恰好一行信封（见下一条）。后端自身的诊断日志不写入 stderr，
  而是整行追加到该机器后端的 stderr 诊断文件（宿主进程传入了 `CCM_BACKEND_STDERR_LOG` 就用该文件，否则为 `~/.cc-monitor/logs/backend/stderr.log`，守护进程的 stderr 也写入这里；
  所在目录不存在 ⇒ 丢弃诊断，不代为创建）。调用方可以把 stderr 整体按 JSON 解析。
- 失败：stderr 输出一行 `{code, said, detail}`（少数码另带 `data`），退出码 2 —— 与帧接口的失败响应来自同一份数据：同一个失败在两种接口上的 `code` · `said` · `detail` · `data` 逐字相同（`detail` 总是存在）。
  带 `--text` ⇒ stderr 是那一句文案 ＋ 下面原样接 `detail` 的几行（与界面「复制详情」复制出的内容相同），不是 JSON。
  手写的几条子命令（`--resident-*` · `--tmux-notify`）失败时也使用同一份信封；未知子命令 ⇒ `unknown_command`，信封相同。
- 路径参数（`path`）经过同一套路径限制（只允许位于该机器的会话记录目录树内）。

## 9. 本机进程之间的文件

全部位于 `~/.cc-monitor/` 下（不允许越出该目录）。共同约束：**UTF-8 无 BOM**（PowerShell 5.1 的 `Out-File -Encoding utf8` 会写入 BOM；写入方用 `[IO.File]::WriteAllText(…, UTF8Encoding($false))`，读取方也剥离一次）·
**原子写**（Rust：临时文件 → 原子替换；PowerShell：单次 `WriteAllText`）· 目录不存在则创建 · 忽略未知字段。

`~/.cc-monitor/` 下有哪些文件、由谁写入、删除后是否丢数据，只以 [INVARIANTS.md](INVARIANTS.md) §2.1 那张表为准（由测试双向比对）；后端自己的文件格式写在写入它的模块头注释中（历史注解：`src/backend/history/history_annotations.rs`），版本与读取方式见 INVARIANTS §2.2；`config.json` 的顶层键全集是 `src/frontend/ui/config.ts` 的 `CONFIG_KEY_OWNERS`。
这里只写进程之间交换的几份文件的格式：

| 文件 | 格式 |
|---|---|
| `ps-await/<PID>.tty` | `{shell_pid, proc_start, tty}`：Linux bash / zsh 终端集成脚本（`src/shared/ccm-aliases.sh`）请求 monitor 识别该终端的窗口；识别成功或失败后删除 |
| `ps-registry/<PID>.json` | `{ps_pid, hwnd, owner_pid, owner_proc_start, ps_proc_start, title_at_bind, registered_at}`：该 shell 显示在哪个窗口；生命周期与 shell 进程相同 |
| `auto-launch.json` | `{auto_launch_enabled, monitor_exe_path}`：由 PowerShell 终端集成脚本的 `__ccm_bind` 读取，决定用 `cc` 启动 claude 时是否同时打开 monitor |
| `opened-windows/<sid>` | 两行：打开该终端的 shell 的标识 `<进程号>-<启动时刻>`、该机器的名字（见下文「切到终端」） |

设置窗口中机器列表那一项的视图模型（`state` · `word` · `said` · `fixes` …）：各机器（含本机，键为 `<local>`）的判定只在后端 `deploy/machine.rs`（本机守护进程响应 `machine-read`、推送 `changed {machine}`；各机器的守护进程连接由本机守护进程自己持有（`control/feeds.rs`），每一轮的结论由它自己记录，无法连接或该机器版本不一致时先执行 `deploy-install`，再请求该机器替换后端；各处的［重新连接］与机器页的启动 · 重试按钮调用 `machine-wake`（返回该机器此刻的视图模型；拒绝码 `unknown_machine` · `disabled` · `busy`（带当时的视图模型）），停止按钮调用 `machine-stop`）。本机后端未启动时没有视图模型，桌面端宿主进程只报告它是否已启动（`local-backend` 事件 · `backend_status` 的 `local`：`up` · `starting` · `down` · `older` · `newer`）；视图模型的结构以金样 `tests/__fixtures__/machine-state.golden.json` 为准。

**Claude Code 自己写入、后端只读的两份文件**（集成方需要自行写 pidfile 时参考）：

- `<claude_dir>/sessions/<PID>.json`：运行中会话的登记表。`kind` 是**排他式**的 —— 缺省或 `"interactive"` 放行、`"bg"` 照常通知（`session_added.background: true`）、**其他任何值都会被隐藏**（要让会话可见，`kind` 要么不写、要么写 `interactive`；同一个 pidfile 的 `kind` 改成其他值，就等于让会话消失）。
  `attachable: false` ⇒ 不提供 attach / 切到终端窗口 / 结束空的 tmux 会话，缺省 ＝ `true`。`procStart` 用于 PID 复用检测：缺省时退化为只检查进程是否存在。
- `<claude_dir>/tasks/<sid>/<id>.json`：任务列表（仅 `<digits>.json` 有效，忽略 `.lock` / `.highwatermark`；读到不完整的 JSON 时跳过该条）。后端监视这个目录树，变化时发送 `changed {tasks, key: sid}`，客户端重新查询 `tasks-list`。

## 切到终端：当前显示这个会话的是哪个窗口

点击 ↗ 时，本机后端查询一次该会话在本机的位置（`session-window`：显示它的终端所带的窗口标识 `LC_CCM_WINDOW` · 该终端进程向上的进程链，或 `opened-windows/<sid>` 中已写好的记录；
本机会话的进程链从连接它的 tmux 客户端开始，不在 tmux 中则从它自身开始；远程会话由本机后端查询该机器上谁连接着它，再用本机的连接表找出打开该连接的进程）。
远程会话的终端由 cc-monitor 打开时 ⇒ 先不查询该机器：打开时（`terminal-ssh` 带了 `sid`）在命令前加一段，运行它的 shell 把自身标识
（`<进程号>-<启动时刻>`）与该机器的名字写入 `<数据目录>/opened-windows/<sid>`（两行，原子写；临时文件：该 shell 退出后，下一次 ↗ 时删除）；
↗ 时本机进程表中该 shell 仍是原来那个、且它自身或其子进程开着 ssh ⇒ 从该 ssh 向上的进程链即为结果，无需查询该机器。不一致时才按上述方式查询该机器。
最后一步在 monitor 中（`bind.rs::bring_session_window`）：先按标识，再沿进程链自下而上（`pick_chain_window`），
每一级先查询它显示在哪个窗口，再看它名下的可见顶层窗口，遇到终端本身即停止（恰好一个窗口 ⇒ 就是它，多个 ⇒ 如实报告无法区分）。

查询进程显示在哪个窗口：
- **Windows**：借用该进程的控制台查询（`AttachConsole` → `GetConsoleWindow` → 所有者）。借用由本二进制的一次性辅助进程完成（隐藏子命令
  `--ccm-console windows <进程号…>`，每个进程输出一行 `<pid> shown 0x<窗口>` · `hidden` · `denied` · `none`），monitor 自身不附加到其他进程的控制台。
  Windows Terminal 每个标签页的伪控制台窗口的所有者就是承载它的窗口；经典控制台就是控制台窗口本身。不需要终端集成脚本，也不需要登记。
  在 Windows Terminal 窗口中再切换到对应的标签页：辅助进程（`--ccm-console tab <进程号> 0x<窗口>`，输出一行 `selected` · `single` · `miss <原因>`）
  借用其控制台设置带标记的标题，通过 UI Automation 找到名称含标记的标签页并选中，再恢复原标题。辅助进程自身有 2 秒预算：到期（UI Automation 卡住）先恢复标题、
  输出 `miss no-uia` 并退出；monitor 最多等待 3 秒，到期只是不再等待、不终止它（终止会把标记留在标题上）。
- **Linux（X11）**：bash / zsh 终端集成脚本在本机桌面打开的 shell 中写入 `ps-await/<PID>.tty`，monitor 向该终端写入修改标题的转义序列设置标记、按标题查找窗口，
  写入 `ps-registry/`（之后通过标题栈恢复原标题）。

## 加一条协议

- **线上命令**：在 `src/backend/stream/inbound/registry/` 中对应功能下添加一条 `CommandSpec`（名称 · 一句说明 · 码 · 字段 ＋ 方向 ＋ 一句说明 · 是否接受负载 · 执行方式），CLI 接口自动派生（子命令判定 `stream::cli::is_subcommand` 随之识别）；重新生成协议参考（`IPC-COMMANDS.md` 与该功能的 `src/shared/ccm/<功能>.md`）。
- **帧字段**：添加到 `src/common/cmd-wire/src/frame.rs` 中 `Frame` 对应分支的类型上，写一行 `///` 说明；只增不改；加入金样；重新生成。
- **CLI 专有子命令**：属于某个功能的加入该功能的 `Feature.oneshots`，不属于任何功能的加入 `stream/oneshot.rs` 的 `ONESHOTS`（子命令 ＋ 用法 ＋ 一句说明 ＋ 实现）；子命令判定按两处合并的全集（`oneshot::all()`）识别。
- **文件**：只允许位于 `~/.cc-monitor/` 下；UTF-8 无 BOM、原子写、忽略未知字段；注明是临时还是持久，临时的注明超时；在 INVARIANTS §2.1 那张表中登记它是事实来源还是缓存。后端自己的文件先在 `relay_route_core` 中添加一个 `Decl` 常量、加入 `OWN_FILES`，读写通过 `Doc::of` 获取的实例（INVARIANTS §2.2）；在进程之间交换的文件，还要在 §9 的表中写明格式。
