# 全局不变量

跨模块约束清单。违反任一条都是 bug，code review 时应该被指出。每条写：性质 · 为什么不能松动 · 谁在守（判据名）。
已由判据钉住的条目只写一句规矩加判据名，细节看判据头注；沿革不写在这里（看 git 历史）。节号被代码与判据头注引用，不改号；删掉的节整节去掉、不留墓碑，节号不复用。

---

## 1. monitor 零侵入 Claude Code 数据源

后端对 `<claude_dir>/projects/**/*.jsonl` 与 `<claude_dir>/sessions/<PID>.json` **只读**；monitor 进程**一个字节都不直接写用户文件**。写用户的文件只经那台机器后端的文件管理面（本机也算），后端没连上 ⇒ 明确报错、不回落。

**例外（穷举，都是用户显式动作）**：

例外的号被代码头注引用，不改号；号不复用。

- 例外 1 · **删历史会话**（本机远端同一条）：帧命令 `files-delete-session`，只收 sid；落点由后端按 sid 照根表找到会话所在那个号的家、在那一家的记录树里找（`agents::locate_session_for_delete_among` → `agents::claudecode::paths::session_file_for_delete_in`：解到底必须恰是 `projects/<项目>/<sid>.jsonl`，链接出界不跟），删前二次确认。
- 例外 2 · **后端自部署**：写那台的 `~/.cc-monitor/bin/`（非用户数据、幂等、按 `deploy-install` 只升不降），绝不碰 `<claude_dir>`。
- 例外 4 · **别名块与别名文件**：rc / `$PROFILE` 里的 BEGIN / END 块（`aliases_block_install` / `aliases_block_remove`，本机远端同一条），经 `Door::put`（§4）。
- 例外 5 · **项目 MCP 配置**：帧命令 `mcp-sync-apply`（装）/ `ext-uninstall-apply`（卸），写面只有那一家声明的项目级 MCP 文件（`project_mcp_of`），只改服务器表里那一节、别的节与写法一字不变（落点必须是那台上的绝对项目目录，不含 `..`），绝不写各家的用户级配置。
- 例外 6 · **公钥推送**：帧命令 `pubkey-push`，只追加到远端 `~/.ssh/authorized_keys`（幂等去重），一律经那台后端 `authorized-keys-add` 写；那台后端不在就没成、先装后端，monitor 侧不再有远端直写。
- 例外 7 · **装整套 ccm skill**：往 `<claude_dir>/skills/<名>/` 写常驻的 ccm 与各功能单开的几份（`src/backend/control/machines/ccm_skill.rs`），四个配套一条不许省：只由两处触发 —— 部署那一趟新的一份后端在那台换进落点（`--place-self`）成功的那一下 · 扩展页 ccm 那一行的确认卡；装不成不挡换进落点，结局照实进部署那一句 · realpath 白名单（解到底仍在 claude 目录底下）· 逐份逐文件比、一致就不写 · 一份要写时先把那一份整目录改名成 `<名>.bak-<秒>`；手拷的旧名只报「需手动删」、不动。

**分叉不是例外**：从某一轮分叉（帧命令 `session-fork`，本体 `control/sessions/launch/fork_write.rs`）只新增一份 `<new-sid>.jsonl`：`create_new(true)`（`O_EXCL`）、只收 sid、原会话零改动。后端写盘只许发生在登记过的模块里（§41.6）。

**起进程不算后端写**：后端起 `ccm` / `claude` 之后由被起的程序写它自己的文件；后端的责任是不替用户决定往它的配置里塞什么。起进程的面逐条登记（后端 `src/backend/clippy.toml` 起进程那一组：`Child::new` · `host::tmux::child` 逐处在调用点放行、写清起什么）。`ccm` 不写 agent 的信任项，也不往会话里按键去答信任框。

**文件管理器不在本约管辖内**：原生文件窗口经后端文件管理写面改用户浏览到的任意文件（会话文件也能改），每次写都是一次直接的用户手势，没有自动 / 后台写。

**多账号的读面**（`src/backend/accounts/manage/library.rs`，零写入、不 shell out）：账号清单 manifest 整份只读、`configDir` 逐条过白名单；`/proc/<pid>/environ` 只抠写死的两个键（`CLAUDE_CONFIG_DIR` · `ANTHROPIC_BASE_URL`，后者只折成「走不走本机中转」一个布尔）；`<configDir>/.claude.json` 只取 `projects[<cwd>].hasTrustDialogAccepted` 一个布尔，且 `configDir` 必须逐字是清单里的一个；`.credentials.json` 只 stat。`sessions/` 必须留在账号库的共享集里（判活靠它）。账号库的改动住 `accounts/manage/`，每次先备份。

**发按键只进本工具建的 tmux 会话**：会话名由后端派生（`control/sessions/launch/ccm/plan.rs`），`control/sessions/terminals/gate_rules.rs::is_ccm_tmux_name` 白名单门控送键；kill 只在精确命中 `@ccm_sid` 时做（§34）。

**为什么不能松动**：核心价值是「看 claude 的输出不破坏它」。用户对「数据源就是我自己的命令痕迹」的信任一旦破了就回不来；写只能是显式的、可见的（「文件与数据」页逐条列出）。

**谁在守**：`src/frontend/clippy.toml` 写盘那一组（壳往盘上写只经 `platform/own_fs.rs`，按落点各一组函数，没有「用户文件」一组）· `dial_move_judge.rs::the_interface_manifest_has_no_ssh_dependency`（monitor 的依赖清单里没有 SSH crate，拿不到远端写的能力） · 后端 `src/backend/clippy.toml` 起进程那一组（`Child::new` · `host::tmux::child` 逐处在调用点放行、写清起什么） · `ccm_skill_tests.rs::a_symlinked_skills_dir_is_refused`。

---

## 2. monitor 自己的 data dir 永远是 `~/.cc-monitor/`

不跟随界面上改的 Claude 数据目录漂移（那一格住本机后端 `prefs.json` 的 `agentHomes`）。一台机器一个家：与后端同一个目录，只给本人（0700）。

**唯一的明文例外 `CCM_DATA_DIR`**（`config.rs::DATA_DIR_ENV`）：只为把整个进程挪到别处跑（自动化测试、一次性复算）。只认绝对路径；空串 == 没设；给了但不合法 ⇒ `None`，**不退回用户真家目录**；它挪的是整个 data dir；默认住址只在 `relay_route_core::monitor_data_dir` 拼，monitor 全树只经 `config.rs::resolve_monitor_data_dir` 派生。常驻后端的套接字也按家算（`relay_route_core::listen_socket_for`），隔离跑的 monitor 有它自己的常驻后端；一个家只有一个常驻后端攥得住 `run/` 的锁。

**为什么不能松动**：读配置不能先解析 Claude 数据目录（填错就再也打不开设置）；换 Claude 目录后偏好不丢；跨进程文件位置稳定。

**谁在守**：`paths_tests.rs` 一族（`with_nothing_set_it_is_the_documented_default` · `a_relative_override_refuses_instead_of_quietly_using_the_real_profile` · `nothing_else_in_the_monitor_tree_builds_that_path_itself` · `the_data_dir_is_spelled_in_one_place` …）。

### 2.1 真相 vs 缓存必须分得清

| 文件 | 类 | 写它的 | 说明 |
|---|---|---|---|
| `config.json` | **真相** | `config.rs` | 界面的设置，顶层键全集是 `src/frontend/ui/config.ts` 的 `CONFIG_KEY_OWNERS` —— 全是用户手填 |
| `history-metadata.json` | **真相** | 本机常驻后端 `history_annotations.rs::annotate_at` · `edit_slice_at` | 按 sid 的星标 · 改名 · 隐藏 · 在哪几组 · 固定；顶层 `groups` 那一节是这台那一片：只记这台有组员的组（名字带 `named` 时刻），最后一位出组那一组就删 |
| `filewin-view.json` | **真相** | `filewin/src/workspace.rs`（整份原子换，后写者赢） | 文件窗口的整窗缩放 |
| `auto-launch.json` | **混（良性）** | `auto_launch.rs` | `enabled` 是真相；`monitor_exe_path` 每次启动自愈改写 |
| `ps-registry/` `ps-await/` | **缓存/IPC** | `bind.rs` | Linux bash / zsh 接入块留的终端记录与认出来的窗口，启动重扫 |
| `logs/` | **缓存/派生** | `logging.rs` · 本机常驻后端 | `monitor/` 按天滚动、留 3 天（§15）；`backend/` 是脱离运行的本机后端 stderr |
| `bin/` `staging/` `logs/backend/` `relay-key` `cache/last-seen.json` `answer-plugin/` `ssh_config` `profiles-written.json` `cache/skeleton/` `cache/listing.json` `cache/remote-listing/` | **缓存** | 本机后端 | 能重建的：程序 · 上传暂存区 · 错误输出 · 中转钥匙（丢了重铸）· 离线那台的上次值 · 答题插件 · 终端用的 ssh 配置 · 上次写出的配置指纹 · 大记录的骨架 · 历史清单缓存（都照记录重扫）· 远端那几台的会话清单副本（照那台再问一次整份） |
| `run/` `backend.json` `prefs.json` `features.json` `plugins.json` `machines.json` `profiles.toml` `aliases.sh` `aliases.ps1` `skill-installs.json` `assets-catalog.json` `chores.json` `plan-review.json` `bookmarks.json` `backups/` `accounts/` `accounts-mcp.json` `apikey-credentials.json` `quota.json` `rotation.json` `rotation.journal` `lineage.json` `lineage.journal` `launch-accounts.json` `session-queue/` `cc-bus/` `outcomes/` `known_hosts` `set-groups.json` `groups-owed.json` `outbox.json` `strategies/` `hosts/` `translate/` `launch-pending/` `screens/` | **真相** | 本机后端 | 删了会丢的：常驻后端的套接字与进程记录 · 退出行为 · 这台的偏好（启动命令 · 每号模型 · 上下文上限 · 各家数据目录）· 这台关了哪几个插件 · 这台接入的独立程序插件（插件名单）· 机器表 · 别名配置 · 装记录 · 资产目录 · 「待办」里的选择 · 计划需手动的认可 · 这台的书签（文件窗口与手机收藏的目录）· 卸外来资产前的备份 · 账号库 · API key · 各号最近的用量与轮换设置 · 会话血缘 · 每条会话上次用的号 · 会话输入队（还没送进会话的那几句，一条会话一份）· cc-bus 的收件箱与已读位置 · 结局簿（按编号记下的写命令结局，一个编号一格）· 各台的主机钥匙（删了下回连上就是首见）· 补足会话建的组与组名的对应 · 组改名与解散没送到别台的待补 · 桌面的待发（说出去、那台还没回执的那几句，那台接上照原编号补交）· 轮换策略的源码 · 托管终端（各自的事实与连接入口；按版本的程序副本也住这里）· 翻译插件存的译文 · 哪几条开着「译」· 目标语言（关了插件也留着）· 起会话便条那个目录（各条会话的上游描述住它底下；便条本身是能丢的）· 屏（各自的事实 · 录下的操作步骤 · 派给屏的活）。目录那一格的类照它底下的声明推（`relay_route_core` 的 `dir_of`：底下有一份是真相，目录就记真相）。声明表（`relay_route_core::OWN_FILES`）里的每一份都在「文件与数据」那一页列着，故意不列的写在 `tests/backend/footprint/data_tests.rs`（每行写为什么）。名字只取 `relay_route_core`：家里那几样（含 `history-metadata.json` · `apikey-credentials.json`）由本机后端 `data-report` 的 `own` 列（`relay_route_core::OWN_HOME_ENTRIES`）；住数据目录的那几样名字住 `relay_route_core::MONITOR_DATA_ENTRIES`，由本机后端 `data-report` 本机那一问列 |

- **真相** = 用户手写 / 意图，删了丢东西、要备份、要迁移友好；**缓存/派生** = 能从别处重建，随便删。
- **新增任何 data dir 文件，必须声明它是哪类**：界面这一侧的（monitor 数据目录）在 `data_paths.rs` 的枚举里（`DataPathInfo.class: DataClass` 非可选）；本机后端家里的（`~/.cc-monitor/`）在 `relay_route_core::OWN_HOME_ENTRIES` 里（后端 `data-report` 的 `own` 照它出、界面照抄）。设置页每行据它显示「删了会丢 / 可随手删」。两边拼起来与上表两向相等（`data_paths_tests.rs`，异源判据）；后端自家那几样另与上表逐样对（`footprint/data_tests.rs`）。

### 2.2 后端自有文件：一份一个声明，读只有三态

- **声明**：后端自己落盘的每一份文件在 `relay_route_core` 里一个 `Decl` 常量（`*_FILE`：落点 `rel` · 状态还是缓存 · 格式与版本 · 读上限 `cap`）。状态写 `Decl::<State>::json(rel, version, floor, cap)`，缓存写 `Decl::<Cache>::json(rel, version, cap)`（缓存不升级，下限就是版本），不是我们格式的写 `Decl::foreign(rel, cap)`。这些常量排成一张 `OWN_FILES`（测试档，判据读）；家里那几样有声明的，`OWN_HOME_ENTRIES` 里「删了会丢」照声明取。
- **读写口**：`src/backend/common/own_state.rs::Doc`，只从声明取（`Doc::of`；读得懂不止一版的挂升级步 `upgrade!`），住写它的那个模块的一个 `const` 里。写只经写句柄 `platform::fs::Own`（订阅号凭据与诊断文件各一个窄句柄）。
- **读三态**：不在 / 读得到 / 读不出来（`Read::Absent` · `Present` · `Unreadable`）。只读常规文件，超过读上限当读不出来。状态读不出来 ⇒ `Unreadable`，调用方不覆盖、照实说出来；缓存读不出来 ⇒ 当没有。
- **版本**（格式是 JSON 的那几份）：顶层整数 `version`，缺了当 1。比声明的 `version` 新 ⇒ 读不出来；比下限 `floor` 老 ⇒ 当没有；中间的依次过升级步（步数恰好 `version - floor`，只挂得上状态）。写是整份写、自动带 `version`；盖比自己新的状态 ⇒ 拒；盖旧版 ⇒ 原文先照字节留成 `<名>.v<N>`。
- **谁在守**：`every_declared_file_is_consistent_and_declared_once`（声明每一行自洽、落点不重）· `home_entries_with_a_declaration_take_their_class_from_it` · `own_doc_guard.rs`（经 `Own` 写的生产文件都有声明、声明只住 `const`、落点全仓不重名）· `own_state_tests.rs`（三态与版本的行为）。

---

## 3. 所有跨进程 JSON 文件 = UTF-8 无 BOM

写入端 Rust 直接写 UTF-8；PowerShell 用 `[System.IO.File]::WriteAllText` ＋ `UTF8Encoding($false)`（禁用 PS 5.1 的 `Out-File -Encoding utf8`，它写 BOM）。读取端解析前剥 BOM。

**为什么不能松动**：`serde_json` 不剥 BOM、直接解析失败：写端多一个 BOM，读端整份读不进来，装上的东西照样在、却一样都不起作用。

---

## 4. profile 等用户文件写入 = 后端 `Door::put`：CAS ＋ backup ＋ 原子替换 ＋ 写后校验 ＋ 回滚

用户文件（rc / `$PROFILE` / `.mcp.json` / skills 目录）只由后端写，规则只有一份：`src/backend/files/write.rs::put_text`（经 `Door::put`）——
① `expect` 必给（读改写之间盘上那份被改过 ⇒ `stale`、不写）· ② 与盘上逐字节相同 ⇒ 不写 · ③ 要备份 ⇒ `O_EXCL` 另存 `<名>.ccm-backup-<毫秒>-<序号>`（沿用原权限位）· ④ 替换：unix 同目录暂存旁名写满后换名上位（原子）；Windows 已在的目标**就地覆盖写**，保住 dst 的 ACL / ADS / 创建时间 · ⑤ 回读逐字节比对，不符回滚 · 盘上有字节却读到空 ⇒ 停。最后一段是链接 ⇒ 改真文件、链接留着。

**为什么不能松动**：用 `MoveFileExW` / rename 拿暂存文件覆盖，会用暂存文件继承来的 ACL 盖掉用户文件上的显式 ACE（Documents 重定向到别的盘的用户会读不了自己的 profile）⇒ Windows 上已在的目标就地覆盖写（与 `ReplaceFileW` 保的是同一样：目标文件自己的 ACL）；OneDrive 占位 / 杀软会让读回成空，纯写就是清空用户内容 ⇒ 备份加回读双保险。

**谁在守**：`tests/backend/files/write_tests.rs` 的 `put_*` 一族（含只在 Windows 上跑的 `put_keeps_explicit_acl_entries_on_windows`）· `src/frontend/clippy.toml` 写盘那一组（壳里 `rename` 一类只在 `platform/own_fs.rs` 放行；用户文件经后端，或 `host_core` 保留目标 ACL 的那一个替换）。

---

## 5. JSONL 单一时序由 seq 字段 + RecordTimeline binary insert 共同保证

后端给每一行分配 per-file 单调递增的 `seq`（从 0 重读时照数不出行、读完发 `session_file_reread` 带行数，客户端从尾段重取；流不重放历史，起点是当前完整行数 ⇒ seq 就是行号，与旁路快照同一个编号空间，§25a）。本机与远端同一个来源（本机会话的行也是本机后端的 `line` 帧）。所有交付路径透传 seq。前端每个 Tab / 查看器持一个 `RecordTimeline`，按 seq 二分插入 DOM。后端交格顺序、切块到达顺序、实时与成批混合，都不影响视觉顺序。seq 保时序、不保投递次数（§25）。

**为什么不能松动**：批 · 实时 · 前插几条路各自到达，靠标志位协调先后就会在交界处出相位错；seq ＋ 二分插入把「后端保序」变成「前端排序」，到达顺序与视觉顺序从此无关。

---

## 6. session 探活双重校验（PID + procStart）

判「同一个活进程」要 PID ＋ 启动时刻两样，住后端：判法只在活会话表 `history/live_table.rs` 的 `author_check` 一处（watcher 加会话那一道闸也经它），共享包 `pidwatch-core`（Linux pidfd · Windows 死亡事件）看守（「还是不是那个进程」由调用方传进去：后端问 `platform/proc.rs::session_alive`）。读法在 `platform/`（Windows `GetProcessTimes`，Linux `/proc/<pid>/stat` 第 22 字段，从最后一个 `)` 之后数），判定两平台共用 `liveness::is_same_live_process`。`procStart` 可缺（§18）、也可能写法对不上；核不上时不只看 PID：pidfile 的修改时刻早于这个进程启动 ⇒ 不活，命令行认得出不是会话（备用进程）⇒ 不活。

**为什么不能松动**：Windows 的 PID 短期复用很常见，只看进程在不在会把旧条目判成活的 ⇒ 僵尸 Tab。

---

## 7. HWND 拉前三重校验

拉前之前必须同时满足：窗口句柄仍有效 ∧ 此刻的属主 pid 等于找到它时的 ∧ 属主的进程创建时间等于找到它时的。任一不符 ⇒ 拒绝拉前并说原因。本机与远端的窗口都是点 ↗ 那一刻沿进程链现找的，过同一道校验。

**为什么不能松动**：窗口句柄复用比 PID 复用还频繁，不校验会把不相干的窗口拉到前面。

---

## 8. Tauri State 必须 `app.manage`

任何 `State<'_, X>` 参数都对应 `setup()` 里一次 `app.manage(x)`。漏了 `cargo check` 抓不住，运行时第一次调用才 panic。改 State 时照 [CONTRIBUTING.md § 3.1](CONTRIBUTING.md) 那几条 grep 找全消费者与跨线程持有者（从代码现查，不另抄清单）。

**为什么不能松动**：漏 `manage` 只在第一次调到那条命令时才 panic，不常走的路径能带着它发好几个版本都没人发现。

---

## 9. 排序的硬规则：一律按 `seq`，禁止按到达顺序

§5 的派生约束，单列便于引用：禁止任何按到达顺序排序 / 拼接的代码（前端临时缓冲、按块先后假设新旧、实时与成批各维护一套顺序）。一切顺序取自 `seq`。

**为什么不能松动**：行顺序就是对话的时间顺序；按到达顺序的捷径总会在某个边界（快照 / 实时 / 切块重放）打乱它。

---

## 10. 长耗时 IO / 系统调用 = `tokio::task::spawn_blocking`

可能阻塞数十毫秒以上的同步调用（Win32 窗口枚举 / 拉前 · 文件系统扫描 · 起子进程）不许直接跑在 IPC 派发线程上：命令写成 `async`，体包进 `spawn_blocking`；async 任务里不许 `std::thread::sleep`（用 `tokio::time::sleep`）。拉前类命令前端再加超时兜底。

**为什么不能松动**：同步的 Tauri 命令跑在 IPC 派发线程上，一个慢命令阻塞期间其余 IPC 全排队，整个界面没反应。

**谁在守**：`sync_command_registry_tests.rs::every_sync_command_is_on_the_whitelist_with_a_reason` · `sync_command_registry_tests.rs::no_sync_command_waits_on_the_outside`。

---

## 11. 跨平台分裂边界

平台原语与平台 cfg 只住 `platform/`（后端与壳各一份）。判据不是「cfg 出现在哪」，是跨 target 编译：后端 `cargo check --all-targets --target x86_64-pc-windows-msvc`（CI）、本地门禁 `winchk` / `winchk-backend` 两格；不带 cfg 的平台代码由 `tests/backend/platform/cfgless_guard.rs` 补盲区；平台降级分支不许凭空返回「成功」（`platform/fallback_guard.rs`）。

**为什么不能松动**：平台代码散出去之后，换平台就要全文 review 一遍；降级分支恒返回「成功」，调用方就照做成了往下走（判活恒真 ⇒ 会话永远不归档），没有任何信号。

---

## 12. 前端 alert 不算错误反馈

关键失败必须：留日志 ＋ 状态栏红色 toast；严重或持续的错误再加顶部 banner。壳推给界面的出错只有一种事件（`ui_error.rs`，事件 `monitor-error`，界面 `backend-errors.ts` 收）；日志行不上屏。

**为什么不能松动**：alert 一闪就被关掉，用户看到了也抓不住关键信息。

---

## 13. CSS portal 元素必须真挂 body

`position: fixed` 的浮层（提示 · 弹窗 · 下拉）必须挂到 `document.body`，不挂当前组件的子树。

**为什么不能松动**：祖先有 `transform` / `filter` / `perspective` / `will-change: transform` 时，fixed 后代的包含块从视口变成那个祖先，坐标就不再是视口坐标。

---

## 14. localStorage / IndexedDB key 必须前缀 `cc-monitor.`

前端持久化到 localStorage / IndexedDB 的键一律以 `cc-monitor.` 开头，只经 `local-storage.ts` 的 `LS_KEYS` 取。主窗口、查看窗、agent 窗共享同一 origin 的存储：非主窗写共享键前必须显式隔离（例：`TabManager.persistLastActive` 在查看窗里不写）。

**为什么不能松动**：同一 origin 的存储在多个窗口与可能的别的 Tauri 应用之间共享；前缀避免撞键，也便于「数据位置」页过滤展示。

---

## 15. logging 子系统失败不能阻塞 monitor 启动

`logging::init()` 在 `tauri::Builder` 之前调用；建日志目录、构造滚动写入器任一失败 ⇒ 退化成只写 stdout，monitor 照样起。已有 subscriber（测试场景）只提示一句、不 panic。

**为什么不能松动**：日志是诊断辅助，不是核心功能；「日志写不了所以 monitor 打不开」不可接受。

---

## 16. monitor 单实例运行

同一用户同一台机器只跑一个 cc-monitor。Windows 由 `tauri-plugin-single-instance` 强制；Linux 由壳自己的 `platform/single_instance.rs`（会话总线上的名字，转交激活令牌，否则 Wayland 上第一个拉不到前台）。两者都必须是 Builder 链上第一个 plugin；第二个实例把参数交给第一个（`platform::window::raise_main` 拉回主窗口）后立即退出。

**为什么不能松动**：两个 monitor 会抢同一批跨进程文件（`auto-launch.json` · `ps-await/` · `ps-registry/` · 日志），双重渲染、认窗口互相踩。

---

## 17. 前端 IPC drain 必须捕获单条记录异常 + 用户数据遍历必须迭代

### 17a. drain 必须 try/catch 单条 record

`events.ts` 的 drain 循环每处理一条都 try/catch：单条抛错只记日志、跳过该条，异常不许逃出循环（否则后面上千条永远滞留）。

### 17b. 用户数据深度的遍历必须迭代而非递归

对记录链、Tab 历史、子运行嵌套这类深度由用户数据决定的遍历，一律用迭代（显式栈 / 拓扑序），不靠 JS 调用栈（例：`common/line_diff.rs::ops` 用迭代 LCS 加格数上界）。

**为什么不能松动**：会话的 parent 链几乎是线性的、几千条是常态，WebView 的栈在一千到一万帧附近触底；炸栈是异常，那一条从此渲染不出来。

---

## 18. Claude Code 写的元数据文件按"宽容 schema" 反序列化

对 Claude Code 写的文件反序列化时，非核心字段一律 `#[serde(default)]` / `Option`，只有绝对必填（`sessionId` · `pid`）强制。适用于 `sessions/<PID>.json`（`procStart` 可缺）· `tasks/<sid>/*.json` · `projects/**/*.jsonl` 的 `agents/claudecode/schema.rs::JsonlRecord`。monitor 自己写的文件 schema 可以严格。

**为什么不能松动**：Claude Code 写 pidfile 偶发漏 `procStart`；字段一必填，整个会话就被静默忽略、漏一个 Tab。

### 18.1 看不懂的记录不静默丢 —— 抢救成 `CcMonitorUnrecognized`

未知 `type`、或已知 `type` 但字段解析失败而原文仍是合法 JSON ⇒ 抢救成 `JsonlRecord::CcMonitorUnrecognized`（留原文与链身份），不出 `parse_line` 之外丢掉；只有连 JSON 都不成立的行才回 `Err`。带链身份（`uuid` / `parentUuid`）的记录不论认不认得都进链（`chain.rs`）。各降级点各记一笔有界的账：计数 · 封顶 · 排序只住通用层 `src/backend/agents/drift.rs` 的 `DriftLedger`，各家只交面、各开一本（Claude Code 在 `agents/claudecode/drift.rs`，Codex 在 `agents/codex/record.rs`），帧命令 `drift-report` 把各家并成一份；设置「诊断」复制出的诊断信息里「未识别数据」那一段就是它。

上屏只分一刀，判在适配层一处（`record_of::quiet_unread_of`）：没见过的 `type` 又没有链身份 ⇒ 那一家的簿记行，不画「认不出的记录」卡，会话事实 `quietUnread` 照实记几行、哪几种；带链身份的、已知类型形状变了的，照旧一行一张卡。

**为什么不能松动**：一条记录静默消失，它的子记录就成了孤儿 ⇒ 主线判定把整支误判成「回退掉的」。

---

## 19. 跨 windows crate 版本 HWND 互操作走 `as isize`

壳直接依赖的 `windows` 与 Tauri 内部用的版本不同（`HWND.0` 一边是 `isize`、一边是 `*mut c_void`），两版本共存。跨版本传 HWND 一律 `tauri_hwnd.0 as isize` 再包成本侧的 `HWND`；不许 `transmute`，也不许强行统一两个版本。

**为什么不能松动**：字段类型不同时 `transmute` 是 UB；Tauri 锁死它的内部依赖，强行对齐会引发连锁升级。

---

## 20. 用户角色的记录要先分「谁说的」

Claude Code 把很多不是人说的东西也写成 `type=user`。判定只有一份，在适配层（Claude：`agents/claudecode/text.rs::user_text`；Codex：`agents/codex/record.rs`），随记录成品带出 `userText.speaker`；渲染 · 排队消息 · 自动切 Tab · 大纲 · 搜索 · 摘录 · 估高 · 子运行收场都读它，界面不看正文认标记。

| 来源 | 怎么认（先字段、后具名框 / 固定句） | 算人说的 |
|---|---|:---:|
| 人打的（含粘贴、采纳的建议、排队时打的） | `origin.kind = human`；认不出的都归这里 | ✓ |
| 斜杠命令 · `!` 输入 | `<command-name>` 三标签 · `<bash-input>` | ✓ |
| `!` 输出 · 本地命令输出 | `<bash-stdout>` / `<bash-stderr>` · `<local-command-stdout>` | ✗ |
| 后台任务通知 | `origin.kind = task-notification` · `<task-notification>` 框 | ✗ |
| 子 agent 来话 / 交回 · 另一个实例来话 | `origin.kind = peer` · `<agent-message>` / `<cross-session-message>` 框 | ✗ |
| （子 agent 侧）主会话派的活 · 后来发的话 | 子 agent 记录首条 · `origin.kind = coordinator` | ✗ |
| 系统注入（提醒 · 技能展开 · 续跑样板 · 定时触发 · 额度恢复续跑） | `isMeta` · `origin.kind = auto-continuation` · 五种包装剥空 | ✗ |
| 压缩摘要 | `isCompactSummary` | ✗ |
| ESC 中断标记 | 整条恰是 `[Request interrupted by user…]` | ✗ |
| 工具结果回灌 | 全是 `tool_result` 块 | ✗ |

**不许松动的三条**：① 认不出的归人（宁可漏判，不吃掉人话）；② 只认具名框（要有收尾）与固定句，不拿「以 `<` 开头」当判据；③ 字段比正文优先。

**为什么**：ESC 中断标记、子 agent 交回、后台通知都被画成过用户气泡、抢过前台。新的「用户行为感知」一律读 `userText.speaker`。

---

## 21. 启动重放滚动稳定性（贴底不抖）

`MessageStream`（`src/frontend/ui/features/sessions/record/stream.ts`）维持贴底时必须守三条：

1. **`snap()` 必须守卫**：只在落后底部超过 1px 时才写 `scrollTop`，禁止每帧无脑重钉。
2. **视口上方插入不手动补偿 `scrollTop`**，交给原生 `overflow-anchor`（禁止给 `.stream` 设 `overflow-anchor: none`；唯一豁免是上翻补批那一个同步任务内临时关、`finally` 还原：`tabs.fillAbove` 与 `session-viewer.maybeFillAbove`）。手动补偿叠加原生锚定会双重位移。
3. **重放期视口上方的旧内容不建 DOM**：没接骨架的 tab 由 `TailWindow` 收纳，`seq < floor` 的只进账本不建卡，后台 tab 空闲时、切过去时再物化尾段；大增量批的中部插入攒到批末一次挂。物化 / 补批插卡前先 `branchFolder.unwrapAll()`、插完 `rebuildNow()`。

   **3b. 接上骨架的 tab / 查看器**：已渲染集 = 尾后缀 ∪ 若干岛，「哪些 seq 没物化」以 `SkeletonView` 的占位为准；往占位里建卡只许经骨架（`fillVisible` / `ensure`）；每次只物化与视口相交的那一段，离视口远的已建卡交回占位（`release`：只在轮与回答的开头切，交回前量真高进账本）；物化 / 交回时钉住视口里最上面那张已渲染卡的屏幕位置；接之前对拍 seq 空间，对不上就不接；接上之后正文不驻留，滚到时按偏移向那台后端取回。

**为什么不能松动**：末块先发的重放会把旧消息逐条插到贴底视口上方，高分屏上分数像素的舍入每帧不同 ⇒ 整块上下抖。只测 `scrollTop` 发现不了（它单调增长），要测可见元素 `getBoundingClientRect().top` 的逐帧反转。

---

## 22. 独立窗口契约

独立窗口（查看窗 · agent 窗 · 设置窗 · 终端窗）违反下列任一条都是**静默失败**（白屏 · 收不到 · 卡死 · 点了没反应）：

1. **建窗的命令必须 `async`**：同步命令跑在主线程，`WebviewWindowBuilder::build()` 又要派发到主线程等 ⇒ 死锁。判据 `lib_window_lifecycle_tests.rs::every_window_building_command_is_async`。
2. **定向事件 target-kind 对齐**：给单个窗口投递用 `emit_to(EventTarget::webview_window(label))` ↔ 前端 `getCurrentWebviewWindow().listen`；禁止 `&str` 目标（`AnyLabel`）配模块级 `listen`（`Any`），Tauri 按 kind 匹配、静默丢。广播（`Any` ↔ `Any`）不受影响。判据 `lib_window_lifecycle_tests.rs::every_emit_to_targets_a_webview_window_not_a_bare_label`。
3. **先注册监听，再触发会交格的订阅**：`listen()` 是异步注册，注册完之前到的事件会丢。
4. **查看窗的精简布局不许塌 grid 行**：隐藏一个 grid item 会让后面的前移落行 ⇒ 只为剩下的 item 定义行数。四个入口各自的模块图与 CSS 清单由 `tests/frontend/ui/entry-graphs.vitest.ts` 钉。
5. **关窗要 `core:window:allow-close`**（`core:window:default` 只含读）。
6. **复用 `dispatcher` 的独立窗口自己调 `dispatcher.start()` ＋ `applyOverrides`**，面板作 overlay 栈底；别手搓窗口级 Esc 监听（会双触发）。
7. **接管了关窗又放行的窗口要 `core:window:allow-destroy`**。判据 `lib_window_lifecycle_tests.rs::a_window_that_lets_close_through_may_destroy_itself`。
8. **界面里调到的每个窗口写口都要在权限里**（`unminimize` · `setFocus` · `minimize` · `hide` · `setTitle` · `setFullscreen` · `setZoom` 各一格）。判据 `capability_registry_tests.rs::every_window_write_the_ui_calls_is_granted`。

---

## 23. 复用 `.stream` 容器的非-Tab 视图必须显式恢复可见

基类 `.stream` 默认 `visibility: hidden`，只有 `.stream.active` 可见（多 Tab 机制）。复用 `.stream` 样式但不归 `TabManager` 管的视图（`SessionViewer`）必须在自己的 CSS 里显式 `visibility: visible`。

**为什么不能松动**：「历史会话点进去空白」就是它：卡片全进了 DOM 却不可见，状态栏照常显示记录数。

---

## 25. 行事件投递是 at-least-once —— 按 uuid 累积状态的前端模块必须自行幂等

行投递不保证恰好一次：重连重放、快照与实时的重叠区是同 seq 重投；截断重读时后端从 0 重数、不逐行重发，发 `session_file_reread` 带行数（前端那个会话整份重来、照宣告那样从尾段取）。两端只消费以 `\n` 结尾的完整行。`tab.seenSeqs` 挡同 seq 重投；**任何按 uuid 累积状态或构建拓扑的前端模块必须对「同一条再来一遍」幂等**（入口按 uuid 拒重、保首见）。

**为什么不能松动**：一条重复记录就能毒化拓扑计数，把整段历史误折成「已被 ESC 回退」；重复的常是不出 DOM 的记录，肉眼看不见、F5 后带毒不自愈。

已知不管的两形：最后一行合法却永远等不到 `\n`（写端被杀）⇒ 永不投递；两次事件之间文件先长再被重写到中间长度 ⇒ 只凭长度检不出截断。

## 25a. 远端 seq 是行号空间——重连碰撞在无截断前提下源头已除

后端连接时把各文件的 seq 计数器初始化为当前完整行数、新行 seq = 行号；旁路快照按行号编号 ⇒ 无截断时重连后的新行 seq 不低于断连前的高水位。断连期间截断（`/clear`）仍可能短暂吞行，靠快照重拉与 §25 的幂等兜底。

## 26. bg 会话门是数据层配置门；后端流模式 flag 必须先于查询模式判定剥离

- 会话是不是后台、此刻在干什么只看后端判好的 `background` · `activity`（那一家的原词不上线）。后台会话是**标注而非过滤**：后端照宣告（`background: true`），显示与否由出口按用户开关定（本机远端两条流同一个口径）。
- **后端任何新的流模式旗标必须在一次性查询模式判定之前从参数里剥掉**（`stream/cli.rs::split_stream_flags`），否则旗标落进查询分支、后端打印结果就退出，monitor 等不到 hello。
- **流要什么不靠协商旗标**：流模式起参只有 `--stream` · `--tz` · `--view`，这条流要什么由声明说（attach 行的 `view` / `--view`）；hello 不带能力 token。`build_id` 管换不换后端。

## 27. 远端会话生命周期信号的两条载荷型约束

- **F5 时起停与骨架先于重放**：就绪点（`event_replay.rs::ready_point`）之前，这条流上的起停帧已经先交（起停帧没 credit 也照交、照扣，不许丢）。
- **缺省一律按最保守的待**：`status` 缺 ⇒ 未知（不加灯）。

## 28. 自造持久身份的护栏

任何会落盘、跨进程或上线的身份标识，必须 **opaque ＋ 稳定 ＋ 出生一次 ＋ 永不从名字 / 路径 / 位置算**。想不清就先别发，用外部已有的稳定 id 顶着（Claude Code 的 `sessionId`）。

持久身份全挂外部稳定 id：会话与历史注解按 `sessionId`（`cmd-wire/src/sessions/history/listing.rs::Table`）· `ps-registry` 按 pid。`origin`（机器表里那一台的名字：`label`，空则回退 `host`；只在拨号核心 `ssh_dial::machine::Host::name` 算，`machines-read` 每行带着它）是用户可控的外部 id，只做结构字段与内存表的键，不当任何落盘登记表的主键；别把它换成从 IP / 路径现算的值。会话 / 后端登记表的主键不许拿 tmux 会话名 · 主机名 · 路径。

**为什么是单向门**：id 一旦被别处引用或落盘就锁死；拿会变的值当键（Claude Code 自己的 `enc(cwd)`）一搬目录历史全对不上。

## 29. 会话生命周期解析规则以权威规格为准，两端不许各自发明

会话生命周期的解析规则（未知记录抢救 · ESC 回退主线 · `end_turn` 判定 · 排队折叠 · api_error 两形 · attachment / isMeta 链 · pidfile 保守缺省 · PID 复用防护）只在后端适配层实现一份，两个前端都吃它的成品（§7 冻结面见 IPC-PROTOCOL）。改规则先改后端那一份；发现别处漂移就对回它，不各自发明。核心判据不许近似（`end_turn` 必须是 `stop_reason == "end_turn"`）。

## 30. tmux ↔ 会话精确映射靠 `@ccm_sid`，不靠名字/目录反推

`/branch` 在同一个 tmux 里把会话从 A 换成 B，tmux 名不变；同一目录常有多个 claude tmux ⇒ 按名字或 `cwd` 反推会撞进别的会话。tmux 用户选项 **`@ccm_sid`** 记「此刻在跑哪个 sid」，写者是后端 `src/backend/control/sessions/terminals/identity_tag/mod.rs`（看到 pidfile 的那一刻读那个进程的 `TMUX_PANE` 定位窗格、对那个窗格打标，`/clear`、`/branch` 跟着重打，零新增节拍）；读它的有三处：终端名单 `terminals-list`（`host::list`，tmux 那一臂是 `host/tmux.rs::parse_rows`）· 身份门 `control/sessions/terminals/gate.rs` · ccm 的会话快照 `common/session_snapshot.rs`；托管终端那一形由托管进程带着同一个 sid。起会话的那一方（ccm · `control/sessions/launch/mod.rs`）一个身份标都不写，**任何破坏性判断只认 `@ccm_sid`**。

**铁律**：attach / resume 一律先按 `sid == @ccm_sid` 精确匹配；已知 sid 无一命中 ⇒ 判「不在任何 tmux」，绝不回退按 `cwd` 抓别的会话。命中多个时：非破坏性动作按第一个继续（界面写明命中几个；`ccm` 接回不另说），破坏性动作（kill · 换号重启）拒绝。

## 31. 一端起的会话另一端必须能接——前端绝不硬编码会话后端命令

会话后端（多路复用器）是机器的属性，不是界面的属性。**前端绝不出现可执行的 `tmux attach` / `new-session` / `send-keys` 字面量**：起 / 接会话的命令一律问后端要（只交一行 `ccm …`，§33）。加任何第二种会话后端之前必须先答「另一端还接得上吗」；登记表主键守 §28。

**谁在守**：`eslint.config.js` 的 `singleDoors`（`src/**/*.ts` 生产段的串里零处 tmux 动词 / `&&`，不开例外；`tests/frontend/ui/single-home-lint.vitest.ts` 证这一项会抓人）。

手机那一侧：列会话 · 附着 · 建会话 · 结束 · 抓屏 · 送字都问那台核心（进终端那一行由 `session-open` 渲、手机原样敲进自己的终端），不改会话级选项。

## 31a. tmux `-t` 目标恒用 `=<名>:` 精确形态——三处同源，禁止任一处退回裸目标

裸 `-t <名>` 按「精确 → 名字开头 → glob」解析：只有 `sib-2` 在时 `kill-session -t sib` 杀掉 `sib-2` 且 rc=0。`=` 只在 target-session 路径上被认，`send-keys` / `capture-pane` / `set-option` 走 pane 解析 ⇒ 必须带尾冒号 `=<名>:`，它是所有动词上都既通用又精确的唯一形式。`new-session -s <名>` 收的是名字，不加 `=` / `:`。e2e 的 shell 探针同样用 `=<名>:`。

构造点只一处：后端 `common/tmux_utf8.rs::exact_target`（argv 那一格，不引号化）；`control/sessions/launch/mod.rs`（argv 直传）· `control/sessions/launch/ccm/plan.rs` · `tmux_utf8::join_session`（渲给客户端的那一行，再引号化）都调它，调用行渲染器（`ccm_invocation.rs` 就地 resume 那一形）由 `ccm_invocation_tests.rs` 那张表逐字节钉。新建的名字走 `gate_rules::new_tmux_name_issue`（禁 glob 与目标语法字符、前导 `-`、控制符、视觉欺骗字符、超长），attach（`ccm --attach`）· 送键那一路的已有会话名走 `gate_rules::existing_tmux_name_issue`（只拒空 · 控制符 · 视觉欺骗字符 · `:`）。

**谁在守**：`exact_target_is_the_exact_match_shape` · `tmux_backend_gate_guard_tests.rs::the_exact_target_is_spelled_in_one_place`（后端生产段 `"={` 只在 `tmux_utf8.rs`） · `tmux_backend_gate_guard_tests.rs::every_target_placeholder_comes_from_exact_target`（monitor 生产段零处 `-t {…}`）。

## 32. 本仓只有暗色主题——别声称"明暗两套都覆盖了"（仓库级事实）

`:root` 设 `color-scheme: dark`，全仓没有 `prefers-color-scheme`；`theme.ts` 的 `TOKENS` 只是暗色调色板内的一组可换值，`--overlay-*` / `--border-*` 是固定值。别在文档或宣传里声称覆盖了浅色。

## 33. 起会话那一行表达不了就放弃，不得近似

monitor 的每一条起会话路径（新起 · resume · 换号重启 · 分叉 · 远端开新会话 · 本机拉起 · cc-bus 派生 · 就地 resume）问那台后端要的都只是一行 `ccm [交给 agent 的…] -- [ccm 自己的…]`；环境、中转地址、身份标记由那台的 `ccm` 在最终 exec 那一处定，外层容器只包这一行，没有第二个写者。**表达不了就放弃**：渲不出 ⇒ 回码 `refused` 带那一句，调用方不回落、不拼第二条。

**谁在守**：`ccm_invocation_tests.rs::every_rendered_ccm_line_is_accepted_by_the_ccm_argv` · `ccm_tests.rs::nothing_but_ccm_renders_a_command_that_starts_an_agent`（后端生产段除 `ccm` 自己的最终 exec 外零处渲出直接起 agent 的命令，一个例外都没有）。

## 33a. `ccm --print` 是平价预言机——它对**环境变量**说的必须逐条等于真跑做的

`ccm --print` 打印将要执行的命令而不执行，全仓把它当离线预言机用。① 凡是真 exec 会设的、`ccm` 自己决定的环境变量，`--print` 必须说出来且顺序对齐；② `--print` 必须是纯的（不查实时 tmux、不写文件、对宿主环境逐字节稳定）——值不知道就打印配方（执行时才求值）。它刻意不说撞名避让退到第几个（要查实时状态）。`--ccm-probe` 首行逐字 `name=ccm`（调用方的能力协商读同一张名片），`capabilities=` 必须覆盖 `src/backend/control/sessions/launch/launch_render/ccm_invocation.rs::CLI_REQUIRED_CAPS`（⊇，不是 ==）。

**谁在守**：`tests/e2e/ccm-contract-parity.sh`（差分 ＋ 每条保住项各一条绝对断言 ＋ 「真跑确实产出了环境」自检 ＋ 顺序两侧各钉一条）。

## 33b. 起会话那一行只由后端渲

起会话交给终端的只有一行 `ccm …`，由那台后端渲（`control/sessions/launch/launch_render/`，经 `session-open` 回包里的 `line`，本机远端同一条）。界面没有渲染器、不留回落：后端答不出就明说失败。建得出来、主路杀不掉的名字不许被铸出来（`backend_kill_tests`）。

用到的能力缺一项就拒，不近似；一个修饰「不出现」时下游的默认若不等于用户的期望，就恒要求那一项能力（`ccm_invocation_tests.rs::unconditional_caps_are_always_required_and_conditional_ones_only_when_used`）。新的一条轴直接是后端起会话请求里的一格（`control/sessions/launch/launch_render/`），界面上「有哪些可选值」现查后端（例：账号 `src/frontend/ui/features/accounts/account-reads.ts::fetchAccounts`）。

## 34. tmux 破坏性/半破坏性命令三道门 + 原子 verify+act

送键与杀会话只走后端（结束：界面 · 手机交 `terminal-end`（按名单句柄或会话 ID，两种宿主同一条），批量停 `sessions-stop` 每一项同它；送字：`terminal-input` · 会话输入队的投递（`faces/sessions/session_send.rs`），就地键入在 `session-open` · 换号重启里头；monitor 一道门都没有、生产段一处 `kill-session` 都没有）。三道门都在后端：

1. **Gate 1（恒强制）**：目标名过 `gate_rules::existing_tmux_name_issue`（空 · 控制符 · 视觉欺骗字符 · `:`）；入口 `kill.rs::admit_existing_name`（送键那一路）· `ccm --attach` · `src/backend/control/sessions/launch/mod.rs::parse_request`。空目标（`=:` 会被当成当前会话）是唯一真正危险的默认值。
2. **Gate 2（身份，并集）**：`control/sessions/terminals/gate.rs::admit`：`is_ccm_tmux_name` 前缀命中**或** `@ccm_sid` 已设（只认事实，不认 `_expect`）。判定本体在 `control/sessions/terminals/gate_rules.rs`。
3. **Gate 3（只对 kill）**：`control/sessions/terminals/gate.rs::admit_destructive`：会话只有一个 window 才许 kill（长出了别的 window ⇒ 有独立于本工具的用户活动）。

**原子 verify ＋ act**：`control/sessions/terminals/gate.rs::probe_with` 一次 `display-message -p -t <目标>` 取回 `session_id` · `@ccm_sid` · `session_windows`，判完之后对拿回来的 `#{session_id}` 句柄下命令，不另按名字发第二条（两次往返之间的窗口可被抢跑）。所有形态都先探一次。**结束终端按名单句柄探**：`terminal-end` · `sessions-stop` 认出名单那一行之后，`gate::admit_destructive(on, row, …)` 探的是那一行的 `row.id`（`#{session_id}`，不复用），在列名单的同一台 tmux 上，不按名字再认一次 ⇒ 列名单之后那个会话没了、同名又起了一个，回 `no_such_session`，新的那一个不被杀；名字只拿来说话与判 Gate 2 的名字规则。后端不在 ⇒ 明确失败（文案 `tmuxControl.channel.*`），不走另一条路做掉。

**谁在守**：`tests/e2e/backend-gate2-acceptance.sh`（真后端 ＋ 真 tmux、私有 `-L` socket，用例逐行来自判定表 `gate2-golden.tsv`，送字那一路借 `terminal-input` 走 `gate::admit_with`——与就地键入同一道门）· `kill_tests.rs::terminal_end_does_not_kill_a_namesake_that_replaced_the_listed_session`（真 tmux 私有 socket：结束按句柄过门）· `tmux_backend_gate_guard_tests.rs`（monitor 侧零第二条路；门生产段不自己列窗格）· 类型：送键（`launch::type_literal` · `press_key` · `send-into` 那一臂）只收 `gate::Admitted`；结束会话只有 `kill::end` 一个口，只收 `gate::Doomed` 或 `launch::JustMade`（本趟刚建、启动命令没送进的空壳）。三样字段私有、不能复制：前两样只有 `control/sessions/terminals/gate.rs` 造得出、只由探测结果 `gate::Probed`（同样私有、不能复制，只有 `probe_with` 造）与门自己按 sid 找到的窗格构造，`JustMade` 只有 `launch.rs` 建会话那一臂造 ⇒ 不过门的送键 / 杀编不过。

## 36. 本地（Windows）那一行也由本机后端出成品——清嵌套会话标记只归 `ccm` 的最终 exec，本地渲染器不重复实现

本机那几形由本机后端出成品（`session-open`，渲在 `control/sessions/launch/launch_render/mod.rs::line_of`）；Windows 那一格也只是一行 `ccm --resume <sid> -- …`（没有 tmux ⇒ 说了进 tmux 的走直路；起会话 · 恢复缺省落托管终端，接回那一行是 `ccm -- --attach <名>`）。**本地渲染器不渲任何清变量的代码**：清 Claude 自己的嵌套会话标记归 `ccm` 在最终 exec 那一处（进程内摘环境，不是一段 PowerShell 语法），本机远端、两个平台同一处。这一形要 `ccm` 在用户的 `PATH` 上。

**谁在守**：`ccm_invocation_tests.rs::windows_launches_go_the_direct_way_and_attach_is_the_thin_client`。

---

## 40. 「本地」= 不走 ssh 的远端 —— 一条路径，transport 是它唯一的差异

本机当成不走 ssh 的远端：凡新增「起会话 / 看会话 / 管配置」的能力，先问它能不能只是远端那条路少一跳 ssh；能，就不许另起一套。本机与远端是同一个后端二进制、同一套帧命令，差别只在载体（本机：本人套接字 / 管道；远端：SSH 上的链路）。

**功能面也要一致**：新能力必须同时落在本机与远端，或者显式登记为天然不对称并写理由。天然不对称的：端口转发（本地没有「转发到自己」）· 多地址故障切换（本地没有地址）· 本机那份后端由宿主启动时自己释放、不经部署命令。Windows 本机是唯一的平台例外（没有 tmux：托管终端照常有，tmux 那一形没有，§36）。

**谁在守**：`parity_ledger`（Tauri 命令逐条：两侧都有，或在白名单里带理由；新增不登记就红）。

---

## 41. 后端的判活信号全部由内核事件驱动 —— 四路事件、判活零定时器、四个盲区如实分类

后端判活零定时器。到点自己醒的只有几处真期限、没有节拍：常驻后端「闲多久退」（没有哪个事件能报「太久没人连」，`stream/entry.rs::serve_listening`，放行恰好两处由 `no_timer_guard.rs` 钉着），以及到点要判一件事、那一刻又没有事件来的那几处（子运行久未动静 · 额度到重置时刻重读 · 会话输入队到点再看 …）；有哪几处只登在 `tests/backend/no_timer_guard.rs` 的 `SELF_WAKE`，这里不另抄。判活与 tmux 观测全部由内核事件驱动，四路事件汇进 `watcher.rs` 的同一个通道，`watch_loop` 阻塞在 `recv()` 上：没有说在跑的会话、也没有在跑的子运行时无超时；有 ⇒ 至多等到最早那个「久未动静」的时刻（一次性期限，到点判一次、重算）。

### 41.1 四路事件（延迟均为真机实测，标明测法）

| 场景 | 事件源 |
|---|---|
| claude 进程退出 / 被强杀 | pidfile inotify ＋ `pidfd`（绑进程实例本身），实测约 18ms |
| 杀掉某台仅剩的会话（tmux server 随之退出） | tmux server 的 `pidfd`，实测约 27ms |
| tmux server 复活 | socket 所在目录的 inotify，实测约 150ms（含去抖） |
| 多个会话里杀掉其中一个 | tmux `session-created / closed / renamed` hook → `--tmux-notify` → SIGUSR1（hook 槽在段 `[50, 100)` 里每个后端实例一格、起时清死槽），实测约 126ms |

第五个触发条件：pidfile 里绑的 sid **真的变了**才重探 tmux（不是每次收到 `.json` 事件 —— CC 每次状态转换都重写 pidfile，那等于变相轮询）；`tmux_reprobe_triggers_on_sid_drift_not_on_every_json_event` 钉着。

### 41.2 一条正确性改进（不只是延迟改进）

PID 死亡判定用 `pidfd` 绑进程实例本身 ⇒ PID 复用在机制上无从发生；`--tmux-notify` 先核 starttime 再发信号，不符即不发。

### 41.3 四个盲区，如实分类

| # | 盲区 | 处置 |
|---|---|---|
| ① | tmux server 复活后 hook 丢失 | socket 目录 inotify ⇒ 「server 起来了」本身是事件，起来就重装 hook |
| ② | 会话活着但卡死 | 说在跑、过了 `runs::STALE_AFTER` 没听见它（状态文件没重写、记录没新字节、也没有在跑的子运行）⇒ 判冻住，脸照「状态不明」画，又听见就回到它说的那一态（`watcher.rs` 的 `frozen_at` · `judge_beats`）；到时限那一刻是主循环的一次性期限，不是节拍 |
| ③ | 整台机器挂掉 | 机器内部无解，靠 monitor 断连说「说不清」、重连自愈 |
| ④ | 已存在的会话上 `@ccm_sid` 变了（`/branch`、`/clear`） | 四路事件一个都不响 ⇒ 由 §41.1 的第五个触发条件接住 |

另有一条：inotify 队列溢出（notify 交 Rescan 或报错）时，`observe/watcher.rs` 投一份整机 `Resync` 走重新对齐那一臂（投出去的那份没被接手之前不再投），`platform/watch_file.rs` 以空批回调一次让调用方全量重判；`pidfd` 对溢出免疫。**绝不为它补定时器。**

### 41.4 红线：绝不为了让守卫变绿而删掉唯一信号源

后端与拨号核心的生产段由 clippy 挡（`src/backend/clippy.toml` 的 `disallowed-methods`，deny）：sleep · 带期限的等待 · interval · 掐表 · 造 `Duration` · 带期限的 `poll`，每用一处在那一处就地放行并写理由（放行的都是一次性期限，不是节拍）。clippy 看不见的两格（交给 shell 的自带循环的串 · 只在 Windows 编的那一臂）留在 `no_timer_guard.rs`；散文里许诺定时 / 轮询兜底的话也归它（只许变少）。

三条派生纪律：① 后端源码的散文里不逐字引守卫的禁用模式（守卫连注释一起扫，改措辞，不改守卫）；② 删一个周期性信号时，要连依赖那个节拍的 e2e 一起跑；③ 源码扫描型守卫「剥测试段」的剥法必须同时防欠剥与过剥 —— 剥法只有共享 crate `src/common/guard-core` 一份，剥完断言残留 `#[test]` 为 0（`guard_core::assert_no_test_code`），扫描面用字节总量下限 ＋ 文件数与独立遍历相等双判据钉住。验证一条守卫只有一种算数：把违规代码分别放进「应被扫到」与「应被剥掉」的位置，看红绿是否相反。

### 41.6 后端的写盘边界（红线 I7）

**后端不许改动用户既有数据：碰盘只经 `platform/fs/` 交出去的几种句柄，写要拿到句柄，句柄只在该造的那几处造**（`readonly_guard.rs` 头注）：

| 句柄 | 谁造 · 交给谁 | 能做什么 |
|---|---|---|
| `Ro` | 不用递 | 只读；`Ro::open` 交回的那一份不实现 `Write` |
| `Face`（写方法只收 `Resolved`） | 分派那一层造，只递给文件管理那一族（`files/write.rs` · `files/commit.rs` …） | 改动动词是闭集；每一处改动之前先过路径解析（`common/root_path.rs::walk_in_root`：逐段只许普通段、解成真路径仍在根下、从根句柄逐段不跟链接地开到那一层，写只经那个目录句柄；跟链接的动词解到底）；这一面不问数据是谁的（文件管理器可以改会话文件） |
| `NewFile` | 只给分叉那两条命令造（`control/sessions/launch/fork_write.rs` 写） | 只会 `O_EXCL` 新建一份此前不存在的文件、一次写满；改 · 删 · 覆盖都拿不到 |
| `Own` · `DiagLog` | 只在启动入口造一次、顺着入口递下去 | 后端自家状态与诊断文件，每份只写它自己那一个（§2.2） |
| 远端（SFTP，不在本机） | `ssh-dial/sftp.rs` | 只往远端 `~/.cc-monitor/staging/` 写，每处改动先过 `ssh-dial/sftp.rs::fenced_remote`；落进用户目录只经远端后端 `files-commit-upload`；换进 `~/.cc-monitor/bin/` · 卸载由传上去的那一份在那台上自己做（`--place-self` · `--unplace-self`）。这一维由 `readonly_guard.rs` 的远端那一层守 |

碰盘只经 `platform/fs/`：`std::fs` · `tokio::fs` 的各函数与开法、`os::unix::fs` 的建链接 · 改属主与扩展特征上那几样、`libc` 按路径或 `*at` 改盘的系统调用列在 `src/backend/clippy.toml` 碰盘那一组（deny），只在 `platform/fs/` 的 `ro` · `face` · `own` 逐处 `expect` 放行。只在 clippy 里红；名单认不出的几形写在那份 toml 的头注里。

谁能造写句柄（`Own` · `DiagLog` · `Face` · `NewFile` 的 `issue`，`Resolved::walk` · `vouch`）、谁能拿跨进程锁（`platform::lock::hold`）也列在同一份名单里（deny），每一处在调用点 `expect` 写理由：多一处造口 clippy 红，放行写在用不到它的地方报「期望没满足」（警告，不红）。

删历史会话（`files-delete-session`）那一道单列：只收 sid、必须是一份会话记录，`readonly_guard::the_file_manager_face_never_asks_the_session_shape` 钉着「问会话形状的只有删会话那三处」。TOCTOU（判定与动手之间的窗）未闭合，如实登记。

**为什么不能松动**：写的能力被钉在几个可审计的洞里，「后端会写盘」不可能悄悄扩散到第二个模块。

### 41.5 兼容与部署

线上只做加法：新帧、新格照加，两端形状对不对得上由握手时的形状指纹管；后端改了行为必须加 `BUILD_ID`，否则已部署的旧后端报同一个 id、不被判陈旧、不自动换，整轮改动在远端休眠（monitor 比的是内嵌字节自报的 id，`byte_table.rs::my_backend_id`）。

---

## 42. 协议文档从代码生成，不手抄

逐格那一半（每一帧的字段 · 每一条命令的字段 / 向 / 码 / 档位 · 每一个 CLI 子命令）只有一个家：代码（`cmd-wire` 的线上类型与它们的 `///`，帧在 `src/common/cmd-wire/src/frame.rs` · 入方向命令注册表 · CLI 子命令表），`src/doc/IPC-COMMANDS.md`（协议级的那些）＋ `src/shared/ccm/<功能>.md`（各功能的命令逐格）由它生成；`src/doc/IPC-PROTOCOL.md` 只写不随命令变的总述。别的文档提到帧命令，名字必须在注册表里。

**为什么不能松动**：手抄的一份会和代码分叉，照文档写的客户端就静默读错字段名；对拍只查得出「名字在」，查不出「说得对」。

**谁在守**：`tests/backend/protocol_doc_gen.rs`（重新生成 == 仓里那份）· `doc_claim_registry_tests.rs::every_frame_command_named_in_the_durable_docs_is_registered`（耐久文档里紧跟在「帧命令」「帧」后面的名字都在注册表里）。

---

## 43. **monitor 侧**的周期性唤醒每一处都要说清 —— 它与 `§41.4` 的范围差写在这里

monitor 生产段每一处会让线程自己醒来的构件（`thread::sleep` · `recv_timeout` · tokio 的 `sleep` · `interval` 一族）都在调用处就地 `#[expect(clippy::disallowed_methods, reason = "…")]`，理由写事件源 · 归谁 · 什么时候能去。它不禁周期行为（界面刷新、重连退避是正当的），要的是节拍不许无声无息地长出来；§41.4 只管后端。

**谁在守**：`src/frontend/clippy.toml` 定时器那一组（壳与文件窗口两个包开成 deny，没写放行就编不过 clippy）· `polling_registry_tests.rs::every_shell_shaped_periodic_wake_is_registered`（monitor 拼进命令行里的 shell 循环，零命中）。

---

## 44. **monitor 侧**起进程只有一条路 —— 而它**不是**「防写盘」

monitor 生产段起进程只经 `spawn_managed`；远端那一侧界面进程一处都不跑（零拨号：问别台一律经本机后端）。它防的是同一件事出现第二条起法（参数拼装、环境擦洗、错误归因一定会漂）与没人认领的子进程；与 §41.6 正交。

**谁在守**：`src/frontend/clippy.toml` 起进程那一组（`Command::new` 只在 `spawn_managed` 放行）· `dial_move_judge.rs::the_monitor_dials_nothing`。

---

## 45. webview 的权限清单**默认拒绝** —— 它是「前端碰不到机器」那一族登记表的共同前提

webview 拿得到的 Tauri 权限只许是登记过的那一批；webview 里跑的代码只许是我们自己的（`withGlobalTauri` 关着、CSP 不放开脚本执行面）。写盘 · 远端执行 · 本机起进程那几张登记表只扫 Rust，它们共同的前提是「前端碰不到机器、只能 `invoke` 我们自己的命令」；本产品渲染的是不受信的会话文本，这个前提一破，那几张表的绿就不说明任何事。文件窗口是独立进程、不是 webview，不在本条射程里。

**谁在守**：`capability_registry_tests.rs::every_webview_permission_is_registered`（清单 ↔ 登记表两向）· `capability_registry_tests.rs::the_webview_execution_surface_stays_closed` · `capability_registry_tests.rs::tauri_loads_capabilities_from_exactly_one_source`。

---

## 46. 每一套检查**要么进门禁，要么登记为什么不进** —— 人群从盘上全集派生，默认拒绝

仓里每一套检查（e2e 套件 · shell 脚本 lint · 共享 crate 的测试 · CI 的每一步 · `package.json` 的测试脚本 · 每一条 `#[ignore]`）必须进门禁（有具体的一步真跑它），或登记在册写清为什么进不了（豁免行不许变成死行）。人群从盘上全集取，不从「已经接上的那批」取。

**为什么不能松动**：不在执行链上的检查与不存在没有区别，还让人以为那件事有人守。

**谁在守**：

| 管哪一类 | 判据 |
|---|---|
| e2e 套件 | `e2e_gate_registry_tests.rs::every_e2e_suite_is_either_gated_or_registered_as_exempt` ＋ 豁免不许变死行；「进门禁」= `tests/scripts/gate.sh` 里一行 `run_e2e <套件>` |
| shell 脚本的 lint | `shell_lint_registry_tests.rs::every_shell_script_is_either_linted_or_registered_as_exempt` |
| 共享 crate 的测试 | `shared_crate_registry_tests.rs::every_shared_crate_is_a_workspace_member` ＋ 门禁 `cargo` 那一格 |
| CI 的每一步 | Linux 那几个 job 一律调门禁（`GATE_ONLY=<格>`）；Windows 两个 job 自己写命令 |
| `package.json` 的测试脚本 | `shared_crate_registry_tests.rs::every_test_script_is_either_run_by_ci_or_registered_as_manual` |
| `#[ignore]` 的判据（两棵 Rust 测试树 ＋ TS 的 skip） | `test_tiers_tests.rs::real_machine_tier_every_ignored_test_is_registered_and_its_trigger_still_reaches_it` |

它不买「进了门禁的那一步真的在跑」（登记的是接线，不是执行）。

---

## 47. 外部来的值拼进 shell、或交给对端之前，**本侧**先过放行判定 —— 不许拿「对端会校验」「这是我们自己的数据」免检

一个值只要从本进程外面来（盘上文件 · manifest · 对端回话 · 用户输入 · 远端目录名），在被拼进 shell 命令串、或交给对端去执行 / 寻址之前，本侧先过一道按这个值的种类写成的放行判定；判不过就在本侧拒，说清哪个值、为什么，一个请求都不发出去。三形：

- **① 标识符类**（cc-bus agent id · 账号名 · 分叉的 sid / 消息 uuid · 本工具建的 tmux 会话名 · ssh 别名 · 端口转发规格）：字符集白名单（闭集）＋ 不许 `-` 开头 ＋ 有上界就钉上界。
- **② 自由文本类**（路径 · 已有 tmux 会话的 attach 目标）：走唯一的 quote ＋ 这种值的形式判定（绝对 · 不含 `..` · 不空）＋ 拒绝集权威表（控制字符 · shell 元字符 · 视觉欺骗字符，`acct-core` 的 `config_dir_char_unsafe` 一族）。这一形是拒绝集，不是白名单。
- **③ 命令片段类**（启动器）：不 quote（要被 shell 拆词、按 alias / PATH 解析），只能是一张对 bash 与 PowerShell 都安全的白名单（ASCII 字母数字 · 空格 · `-_./` · 打头的 `~/`），住 `shell_quote_core::launcher_refused_char`。

本侧判的是**形状**，不是成员资格（「这个账号存不存在」归拥有那份名单的一方）。cc-bus 的 id 在后端交给 `cc-bus send` / `cc-bus log` 之前判（拒码 `bad_id`），规则住 `shell_quote_core::bus_id_ok`。

**为什么不能松动**：对端校验的是它自己的入口，本侧不判，拼错的那一段已经在路上了（收掉一个 agent 的后果是杀掉一棵进程树）；盘上真出现过没人预料的 id（一份名叫 `--help.jsonl` 的收件箱文件）。

**谁在守**：`ccm_invocation_tests.rs::every_value_is_judged_before_it_becomes_a_ccm_argument` · `fork_write_tests.rs::the_fork_ids_are_whitelisted_at_the_frame_face` · `cc_bus_tests.rs::bus_ids_are_judged_here_before_they_reach_cc_bus` · `plan_tests.rs::a_session_name_that_would_confuse_tmux_is_refused` · `plan_tests.rs::free_text_values_pass_real_names_and_refuse_what_the_quote_cannot_hold` · `plan_tests.rs::a_launcher_is_one_command_fragment_from_the_shared_whitelist` · `library_tests.rs::unsafe_config_dirs_are_dropped` · `dial_forwards_tests.rs::the_spec_fence_stands_before_any_lookup_or_dial` · `dial_terminal_tests.rs::the_open_terminal_cwd_passes_real_names_and_refuses_what_quote_cannot_hold` · `mcp_edit_tests.rs::relative_or_dotdot_project_dirs_are_refused` · `lib_invariant_population_tests.rs::every_file_that_quotes_a_value_into_a_shell_line_is_registered`（拼值进 shell 的文件逐份登记）。

---

## 48. 本机常驻后端的宿主三条：**门由内核给 · 脱离后不留僵尸 · 测试里起真后端必须 fail-closed 地隔离用户 tmux**

常驻后端一旦脱离了起它的 monitor，就不再有父进程看着：谁能连上它、它死了谁收、测试里起的那一个会不会碰到用户的东西，各有一条硬规矩。

### 48.1 门由内核给（本人通道，没有钥匙）

常驻后端只听这台家里的一个 Unix 套接字 `<家>/run/backend.sock`（路径只由共享 crate `relay_route_core::listen_socket_for` 算）。`run/` 只给本人（`0700`），每条连接再核对端 uid（共享 crate `own-chan`），不同 ⇒ 关掉、出声；在听的那一个攥着 `run/` 的独占锁，抢不到就带「已有人在听」的退出码退。attach 行只是 `{"attach":true}`（可带 `tz` · `mine` · `deflate` · `watch` · `folded`，类型 `cmd_wire::attach::AttachLine`），形状不对 ⇒ `malformed-attach`；带了 `mine` ⇒ 回话里是这台相对它的新旧；带了 `deflate` ⇒ 回话认它，之后这台写过去的字节整条是一个 raw deflate 流（每帧 full flush，帧之间不回指，同一次排空里的几帧也一样，`wire::listen::Down`）：外来内容借密文长度猜不到别的帧里的秘密；代价是成批的小帧（attach 之后补报那一阵）多花字节，冷开那几页一页一帧、几乎不变。远端经 ssh 跑 `ccm -- --resident-attach` 小中继去连那台的套接字。常驻后端起子进程时清掉常驻开关、诊断文件与后端内部那几族环境（`platform/child_env.rs`）。沙箱跑（`CCM_SANDBOX=1`）却要占本账号真家目录里的门牌 ⇒ 拒绝起。文件窗口的通道不监听（父子管道，`chan/host.rs::serve_window`）。

**为什么不能松动**：回环 TCP 口没有权限位，只能靠一把钥匙补，而钥匙文件会被别的实例改写（远端从此一直被拒）；内核给的本人门不靠钥匙，能连上套接字的只有本账号自己的进程。

**谁在守**：`listen_tests.rs::the_resident_switch_is_empty_one_or_refused` · `listen_tests.rs::the_attach_reply_says_how_this_build_stands_against_the_clients` · `listen_on_control_tests.rs::refusal_reasons_are_a_closed_set` · `lib_tests.rs::the_dir_lock_is_exclusive_and_released_on_drop` · `lib_tests.rs::a_peer_with_my_uid_is_ours_and_nobody_means_nobody` · `main_claim_tests.rs::a_late_starter_that_cannot_claim_never_touches_the_log_or_the_socket` · `main_claim_tests.rs::a_sandboxed_start_refuses_the_real_home` · `resident_tests.rs::the_sandbox_refusal_truth_table` · `cross_tests.rs::a_child_never_inherits_the_backend_internal_families` · `local_backend_host_tests.rs::the_host_never_writes_the_resident_dir_and_carries_no_key` · `local_backend_host_tests.rs::a_stranger_on_our_port_is_refused_out_loud_not_silently_reused` · `feed_tests.rs::a_relay_still_absent_after_ensure_is_one_transient_failure` · e2e `local-backend-supervise.sh`。

#### 48.1a 中转口的钥匙

中转口（常驻后端进程内的回环口，本机远端同一份代码）每条请求在读请求体、问上游选择之前过三问：带 `Origin` ⇒ 403；`Host` 不是回环字面量、缺或不止一个 ⇒ 421（防 DNS rebinding）；路径第一段不是钥匙 ⇒ 403（先过形状闸，再问宿主递进去的比对口；比对口由 `creds_core::SecretKey::matches` 造，定长时间）。过了才剥掉那一段交给路由（「钥匙对、没这条路由」是 404，与 403 可分）。

**一把根钥匙、门上三个范围**：根钥匙 `~/.cc-monitor/relay-key`（`0600`，256 位，中转绑上口之后读回或铸，跨重起不变）开 `/s/` 与 `/t/`，门上照收、地址里不插它；只许直通那一把与各条 `/s/` 路由的路由钥匙都不落盘，由根钥匙派生（`relay/key.rs::pass_of` · `route_of`）：只许直通那一把只开 `/t/`（门把进门范围随下游鉴权头交给上游选择：只许直通进门的 `/t/` 一发只在它带的令牌就是账号库里这一家某个订阅号盘上那一把时才换号，否则不代入本机号的任何凭据，`accounts/relay/mod.rs::Accounts::may_swap`），路由钥匙只开它自己那一条 `/s/` 路由。插哪一把按地址的路由定（`relay/key.rs::KeyKind::for_url`：`/s/` 那一条的路由钥匙、`/t/` 只许直通）；插钥匙只在 `relay/key.rs::keyed_with_key_on_disk` 一处。交给终端的那一行 `ccm …` 不带地址也不带钥匙，`ccm` 在最终 exec 那一处读文件、拼进 agent 环境；非得经 shell 那一趟，地址进环境的那一家插好钥匙的地址经 sh 的环境 `CCM_RELAY_URL_KEYED` 交（`ccm/plan.rs::render_for_shell`），不进 `sh -c` 的参数；帧命令 `ccm-print` 的别名预览里钥匙段只出掩码 ⇒ 根钥匙不进任何地址。地址只能进 argv 的那一家（Codex）走 `/s/` 时地址里不带钥匙（`accounts/relay/endpoint.rs::key_rides_in_address`）：那一家照号目录里自己的 key（`auth.json` 的 `OPENAI_API_KEY`，只本人可读）发 `Authorization: Bearer`；门在 `/s/` 路径里没有钥匙段时把头里那一串连同目标交给真 key 比对口（`Destinations::key_opens`：上游选择照表里那个号那一行的 key 定长比对，只回布尔），答对 ⇒ `door::Verdict::PassBearerKey`，中转放行就摘掉那个头、上游那一跳的鉴权头由上游选择照那一行写；中转那三把钥匙放进头里不认 ⇒ 参数 · shell 那一行 · Codex 日志里都没有路由钥匙。拿得到那把 key 的进程本来就能直打上游，经本机回环交给中转没有多一处暴露。用户选「直接敲的 agent 也走中转」时，「待办」里要贴的那一段插的是只许直通那一把（那条地址恒是 `/t/`）；贴过的旧地址里的钥匙段显示成 `…`。全权那一把不进线上帧。

**为什么不能松动**：中转会代入账号的凭据打上游；门开着，同机任何进程（别的用户、浏览器里的网页）就能以这个账号的额度发请求。

**谁在守**：`door_tests.rs::only_the_exact_key_as_the_first_segment_gets_in` · `door_tests.rs::the_pass_key_gets_in_but_only_for_passthrough_routes` · `door_tests.rs::any_origin_header_is_refused_before_the_key_is_looked_at` · `door_tests.rs::only_a_loopback_literal_host_gets_in` · `door_tests.rs::the_three_refusals_are_distinct_faces` · `door_tests.rs::the_accounts_own_key_in_the_bearer_header_opens_only_its_own_route` · `door_tests.rs::the_relay_keys_in_the_bearer_header_open_nothing` · `server_tests.rs::the_accounts_own_key_from_the_bearer_header_opens_the_route_and_is_stripped_before_resolve` · `server_tests.rs::a_route_key_or_a_wrong_key_in_the_bearer_header_is_refused_at_the_door` · `mod_tests.rs::the_real_key_check_opens_only_with_that_accounts_own_key` · `mod_tests.rs::the_real_key_check_follows_a_reloaded_table` · `plan_tests.rs::the_relay_is_injected_the_way_that_family_declares` · `plan_tests.rs::at_exec_only_the_env_family_gets_the_route_key_on_a_substitute_address` · `oauth_tests.rs::a_key_table_account_s_directory_key_is_not_a_directory_key` · `chores_gather_tests.rs::待办里的钥匙只有只许直通那一把` · `key_tests.rs::the_key_file_is_minted_once_private_and_read_back_across_restarts` · `server_tests.rs::rk1_the_minted_key_never_shows_up_in_logs_tee_argv_env_or_upstream` · `plan_tests.rs::the_relay_address_is_decided_at_the_final_exec_and_only_there` · `plan_tests.rs::an_inherited_relay_address_of_ours_never_goes_into_the_pane`。诚实边界：`ccm` 是一次性进程，读不到常驻后端的监听状态 ⇒ 钥匙文件在、口被别人占着时会被认成在听（`accounts/relay/endpoint.rs::relay_for_exec`）。

### 48.2 脱离后不留僵尸

脱离起的后端（Linux 上 `process_group`，不改父子关系）无论怎么死，进程表里那个 pid 都要消失、不许停在 `Z`；收尸走 `local_backend_host.rs::reap_detached`，收完 pid 与二进制路径仍留在句柄里（停那一步还要核身份）。只量了 Linux。

**谁在守**：`local_backend_host_tests.rs::e2e_a_detached_backend_that_dies_leaves_no_zombie`。

### 48.3 测试里起真后端必须 fail-closed 地隔离用户 tmux

**仓里每一处起 tmux 的地方都说清连哪台 server**：测试与脚本显式 `-S <私有 socket>` / `-L <私有名>`（或挂强插 `-L` 的共享原语 `tests/e2e/tmux-shim.sh`）并摘掉继承来的 `$TMUX` 与 `TMUX_PANE`（`env -u TMUX -u TMUX_PANE` · `. sandbox-env.sh`）；产品代码只经 `platform::child::Child` 起 tmux（测试构建里那一道 `tests/backend/platform/child_tmux_fence.rs` 摘掉 `$TMUX` / `TMUX_PANE` 并落到本进程自己的空目录）。起真后端二进制的测试必须经唯一的口拿到私有 tmux（shim 放进后端 `PATH` 最前），拿不到就炸、不许降级裸跑；进程内走到 `identity_tag::tag` 的测试必须注入假 tmux，没注入就在入口炸。只靠 `TMUX_TMPDIR` 不算隔离（`$TMUX` 一有值就压过它）。

**为什么不能松动**：后端一上来就往连得到的 tmux server 装全局 hook；不隔离就是去改用户真 tmux。靠 `TMUX_TMPDIR` 的隔离被 `$TMUX` 压过、一句 `kill-server` 就打掉开发机上正在用的 server。

**谁在守**：`e2e_gate_registry_tests.rs::every_tmux_call_names_its_server_and_drops_the_inherited_tmux`（`src/` ＋ `tests/` 全部脚本与代码）· `e2e_gate_registry_tests.rs::no_e2e_suite_isolates_with_tmux_tmpdir` · `e2e_gate_registry_tests.rs::the_tmux_shim_primitive_has_exactly_one_home` · `local_backend_host_tests.rs::every_test_that_starts_the_real_backend_demands_a_private_tmux` · `local_backend_host_tests.rs::the_one_shim_gate_really_fails_closed` · `local_backend_tests.rs::every_real_backend_e2e_demands_a_private_tmux_dir` · `identity_tag_tests.rs::an_in_process_tag_without_a_fake_tmux_blows_up`。程序名在变量里的调用（`"$REALTMUX"` · `Command::new(&tmux)`）判据认不出。

---

## 49. tmux 的**打印通道必须是 UTF-8**，按 TAB 切出来的段数**下溢必须出声**

每一处按格式串读 tmux 打印通道的调用点（`list-sessions -F` · `ls -F` · `display-message -p`）起的都必须是 UTF-8 客户端：argv 直传与跨 SSH 的命令串用旗 `UTF8_CLIENT_FLAG`（必须排在子命令之前）；`sh -c '<多分支脚本>'` 用环境 `UTF8_CLIENT_ENV`；按 TAB 切的，段数小于预期 ⇒ 出声，这一行不当好数据。口径只有一个家：后端 `common/tmux_utf8.rs`。

**为什么不能松动**：tmux 判客户端是不是 UTF-8 只看 `LC_ALL` → `LC_CTYPE` → `LANG` 第一个非空值；一旦不是，输出里的 TAB 与非 ASCII 全被改写成 `_`、退出码仍是 0 ⇒ 会话从列表里静默消失。改写是每客户端全有全无的，所以下溢是完备检测器。

**谁在守**：`gate_tests.rs::the_gate_tmux_call_asks_for_a_utf8_client_before_the_subcommand` · `host/tmux_tests.rs::every_list_panes_asks_for_a_utf8_client_before_the_subcommand` · `tmux_observe_tests.rs::every_sh_call_site_in_this_module_carries_the_utf8_env` · `session_snapshot_tests.rs::the_one_list_sessions_call_asks_for_a_utf8_client_before_the_subcommand` · `gate_tests.rs::the_underflow_predicate_catches_the_real_dirty_bytes` · `tmux_observe_tests.rs::the_underflow_predicate_only_fires_downward` · `host/tmux_tests.rs::a_tab_starved_line_is_dropped_instead_of_becoming_a_session` · `tmux_utf8_tests.rs::each_kou_jing_has_exactly_one_home_and_it_is_this_file` · `lib_invariant_population_tests.rs::every_tmux_print_site_is_registered_with_how_it_carries_utf8`（人群：每一处「打印子命令 ＋ `-F` / `-p`」== 登记表）· `tmux_backend_gate_guard_tests.rs::utf8_client_kou_jing_has_one_home_and_this_side_has_none`。上溢不管。

---

## 50. 全仓的规矩：改动之前先对一遍

上面各节是一件件具体的约束；下面这几条管全仓的每一处改动，违反了不进。每条一句规矩，细节与判据在指着的那一处。

| 规矩 | 一句话 | 细节 · 谁在守 |
|---|---|---|
| 一个事实只住一处 | 每件事实只有一个写者、一处声明，别处读它或从它生成；不写第二个读同一份源的函数、不写「两处读出来一样」的对拍。界面只存「在看什么」与「手上正在改的」 | 界面各留一份读口的例外只有 `judgment-single-home.vitest.ts` 的 `MIRROR_EXCEPTIONS` |
| 一个概念一个名字一个值域 | 代码 · 线上 · 文案里各只一个名字、一个值域；特例是已有概念的一个值，不新开类型、不新开开关 | 新的对外词先进 `src/shared/copy/terms.json` |
| 判定只在核心算一次 | 判定 · 汇总 · 写句子 · 格式化只在那台后端、拨号端核心（桌面在本机后端里，手机在嵌的核心里）；契约 crate 里放什么照 [ARCHITECTURE.md](ARCHITECTURE.md) §2.7 的分类；出口只挑格 · 筛排 · 截 · 装运 | [ARCHITECTURE.md](ARCHITECTURE.md) §2.9 |
| 边界上只过类型和码 | 过边界的是生成的类型 ＋ 码 ＋ 身份，不是原文字段、手抄的镜像或人话；判不了就说判不了，破坏性动作碰上判不了就拒；认不出的帧每种报一次、缺必填格报契约对不上，不补默认值 | ARCHITECTURE §3.7 · §42 |
| 本机就是一台远端 | 本机与远端同一个后端、同一套命令、同一条帧路，分叉只在载体；后端不在这件事就不发生，不本地兜、不填像真的数 | §40 |
| 跨台写命令：结局三态，再发无害，不明就问主人 | 每条命令在登记行上声明写法（不改 · 目标态 · 条件写 · 带键 · 动作）；会自动重交的只许目标态 · 条件写 · 带键；结局只分没发出 · 主人说了 · 不知道，「不知道」（`unsure`）不说成失败或离线，按编号问主人那一份结局簿（`outcome`）；客户端的钟不进写命令入参。界面带 `machine` 的那一问走的 `feeds::forward` 同样分：写出去之后断开 · 超时回 `unsure`，能证明没发出才回 `unreachable`。现状：结局簿只挂上一部分（未迁的照 `NOT_YET`，每行写着为什么），`outcome` 已登进命令表；手机与桌面界面还没有「不知道」这一态（照旧画成离线 · 失败） | ARCHITECTURE §3.2 · `write_kind_tests.rs` · `feeds_tests.rs` · `keyed_scan_tests.rs` |
| 机制与策略分开 | 下层只给事实与动作，「选哪个」住可替换的那一层（策略文件 · 出口的声明 · 用户设置）；被用的一方不认识用的一方，「A 怎么用 B」住在 A 里、只经 B 的公开接口 | ARCHITECTURE §2.10 · §2.11 |
| 每样东西写得出谁在用、哪一版删 | 命令 · 帧字段 · 主题 · 冻结格写得出生产环境里谁在调；迁移与兼容分支写得出哪一版删（版本号），到期还在就红 | — |
| 判据与文档只写现在成立的 | 一条判据守一句不变量、写得出什么时候删它，编译器挡得住的不写扫文字的判据；文档与注释只写现在的形状，名字与数要么生成、要么有判据对拍，历史交给 git | ARCHITECTURE §7 |
| 测试只在沙箱里跑 | 每条修复先写会红的测试；tmux 显式指私有 server、清掉继承的 `$TMUX`，起后端的连 `HOME` 一起隔离；不碰真家目录、真号、真机器，不往仓的工作树里写 | §48.3 |
| 生成物只在并进主线那一处重打 | 线上类型 · 命令表 · 手机 Kotlin · 协议参考 · 金样 · `BUILD_ID` 在各分支并到一起之后重打一次，各开发分支不提交重打的；合并 · 推送 · 发版只由那一处做 | ARCHITECTURE §3.7 · [RELEASING.md](RELEASING.md) |
| 仓里不引仓外 | 代码 · 注释 · 文档 · 文案不写仓外的东西（本机路径 · 机器名 · 账号 · 仓外的笔记与编号），依据就地写成一句话 | `no_outside_refs_tests.rs` |
| 依赖与借鉴的许可 | 依赖只收 MIT / Apache 兼容的，搬进来的代码带版权声明；GPL / AGPL / FSL 只借交互、不进依赖 | — |
| 文案只住一张表 | 对外的字只从 `src/shared/copy/table/` 底下各份取 | ARCHITECTURE §3.6 |
| 只动自家那一块 | 用户的文件里只写 cc-monitor 自己那一块（接入块 · 同步的 MCP · 自己装的 skill · `~/.cc-monitor/`），写了的每一处在「文件与数据」里有撤回入口；要用户动手的进「待办」 | §1 · §4 |
| 状态文件抬格式下限之前，盘上先已是新版 | 换格式时常驻起来写回一次新版（原文另存 `.v<N>`）；抬下限至少隔一个发版，读到太老的照实说一句 | §2.2 |
| 新加一份落盘文件三处登记 | 同一个改动里：`relay_route_core` 的 `MONITOR_DATA_ENTRIES` 或 `OWN_HOME_ENTRIES` · 文案表那一行 · §2.1 那张表的一格 | §2.1 · §2.2 |
| 后端碰盘 · 起进程 · 出网 · 取时刻各只一口 | 碰盘与写句柄只经平台层，起子进程只经起进程原语，出站 TCP 只经出网口，取此刻只经 `common::time::now` | ARCHITECTURE §2.2 · `src/backend/clippy.toml` |
| 控制面与观测层互不引用 | 两个包谁也不引谁，要对方的东西由上一层交进来 | ARCHITECTURE §2.3（引了编不过） |
| 壳碰操作系统只经平台层 | 壳里起子进程 · 开终端 · 打开文件或网址 · 窗口修补只在壳的 `platform/` | §11 · §44 |
| 文件窗口两边各只一条门 | 文件窗口只够得着共用 crate，不引壳、不引后端；壳起它 · 跟它说话只经 `filewin/` | `contract_crate_guard_tests.rs` |
| 界面只画不存 | 界面不缓存业务数据，收到成品就画；界面自己的状态只有一份，经同一个 pub-sub 发；读口失败原样抛通道交来的错 | ARCHITECTURE §2.1 |
| 界面写本机配置 · 剪贴板各只一个口 | `config.json` 只经 `config.ts` 的 `patchConfig`；剪贴板只经 `clipboard.ts`；「在文件夹中显示」只经 `reveal-in-folder.ts`；localStorage 只经 `local-storage.ts` | §14 · eslint |
| 通用部件只在 kit 建 | 弹层 · 下拉 · 右键菜单 · 回执与报错 · 控件 · 占位这类只在 `src/frontend/ui/kit/` 建一份，各处经它要 | eslint `singleDoors` |
| 推送与钟点触发的重画经 `whenFree` 换 | 换掉的那块里有可点的东西时经 kit 的 `morph` / `place` 换，不直接 `replaceChildren` | — |
| 界面里 Esc 只住层栈 | 元素不自己挂 Esc；要收 Esc 的面板 · 弹层 · 会打字的地方开着时压一层，一下只退一层 | §22 第 6 条 |
| 界面照 Claude app 的手感 | 不主动找人、不夺焦点；读不出 · 离线 · 过期 · 部分 · 状态不明各有自己的样子；撤得回的直接做 ＋［撤销］，撤不回的才确认 | — |
| 手机屏只用 core-ui | 手机各屏的件与令牌只取 `core-ui`；命令名只取生成的那一份，不手写字符串 | ARCHITECTURE §3.9 |

---

## 修改本文档

加一条不变量：加到对应位置并编号；在守它的模块头注或判据头注里引 `INVARIANTS §N`（`doc_claim_registry_tests.rs::every_invariants_section_cited_in_code_exists` 核那一节真在）；写清「谁在守」。已由判据钉住的条目正文只留一句规矩加判据名。松动一条：先写清新的约束是什么、为什么旧的可以松，全仓找全受影响处。
