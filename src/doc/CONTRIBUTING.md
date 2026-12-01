# 贡献者手册

给 cc-monitor 加东西、撤东西之前先读这份：先认清一件事该放在哪一层，再照对应的做法动手；漏了哪一步，多半有一条判据会红并点名。

架构 → [ARCHITECTURE.md](ARCHITECTURE.md)。不变量 → [INVARIANTS.md](INVARIANTS.md)。开发环境与测试 → [DEVELOPMENT.md](DEVELOPMENT.md)。发版 → [RELEASING.md](RELEASING.md)。

---

## 1. 动手前先答的几问

- **它是判定还是排版？** 判定（口径 · 命令串 · 全会话事实 · 这一发走哪）一律在后端；前端只把后端给的成品排版成像素、收手势。
- **本机与远端是不是同一条路？** 本机就是不走 ssh 的远端：同一个后端、同一条帧命令，只差 `origin`。别为本机单写一条。
- **后端不在时怎么办？** 不在就说清楚、不发生，不许「问不到就自己干一遍」（那会让同一件事有两份实现，写操作还会有两道宽窄不同的围栏）。
- **这个判定 / 这个数有没有第二个家？** 一个判定只许一个家，一个数只许一个住址；要两侧共用的只放契约（`src/common/` 的共享 crate），不放判定。
- **会不会写用户的文件？** 会 ⇒ 只经那台后端的文件管理面，并在「文件与数据」页看得见。

---

## 2. 加东西

### 2.1 加一条后端帧命令（界面要一件新成品）

界面要的新东西几乎都是这一形：那台后端算好，界面 `call(origin, op, …)` 拿成品。

1. **本体**放进它该在的那一层：产出观测的读进 `observe/`，改状态、或只喂控制决策的查询进 `control/`，写用户文件经 `files/write.rs` 那一族；入参出参用结构，不拼 shell 串。
2. **类型**：入参与回包是线上类型，住契约 `src/common/cmd-wire/src/<功能>/`（或那个功能的 `faces/<功能>/` 里，照同功能已有的那几条放）。有 Rust 客户端（壳 · 文件窗口 · 手机核心）要按类型发 · 解的，或处理器想用 `by_call!` 的，在 `cmd-wire/src/call.rs` 的 `calls!` 表加一行 `入参 => "命令名", 回包;`（名字与回包挂在入参类型上）。
3. **处理器**住 `faces/<功能>/`：`impl Command`（入参类型在 `calls!` 表里的写 `by_call!(入参);` 取名字与两型，不另写一遍），错误码用 `codes!` 声明，只列这条命令自己的码（`bad_args` / `BadArgs` 由宏自动排在最前，不必写），`impl Handle` 调本体、把结果写成成品。
4. **登记**进它那个功能的登记处 `src/backend/stream/inbound/registry/<功能>.rs`：`FEATURE` 的 `commands` 里一行（`typed::blocking::<处理器>("一句话")` 一类），带写法（`.reads()` · `.action()` …，ARCHITECTURE §3.2「写法与结局」）；回包里住着登过的成品的，写 `.places(..)` 说在哪几处（ARCHITECTURE §2.9）。`hello` 的命令名单从命令表派生，不另写。有哪几个功能、什么先后照 `registry/mod.rs` 的 `FEATURES`，一行一个（文件与表对不上由 `inbound_structure_guards.rs::the_registry_files_are_exactly_the_features` 报）。
5. **CLI 面**：帧命令默认派生同名的一次性子命令；只在流面上有意义的（读本进程里的 watcher、中转或转发账）在它那一行登记上写 `.stream_only("理由")`（`registry/<功能>.rs`）。
6. **生成物与版本号分支上不动**：协议参考（[IPC-COMMANDS.md](IPC-COMMANDS.md) ＋ `src/shared/ccm/<功能>.md`）· 界面命令表与线上类型 · 手机 Kotlin · 金样都从代码生成；开发分支只改代码与登记，这几样连同 `BUILD_ID` 只在合并树上统一重打、打号（合并分支的名字只登在 `tests/scripts/tree-facts.sh`；`tests/scripts/generated-drift.sh --write` 只认合并树，别的树上拒；[ARCHITECTURE §3.7](ARCHITECTURE.md#37-生成类型) · §3.8 · [RELEASING.md](RELEASING.md)）。快检里「加了子命令要打版本号」那一条单列成「待打版本号」，不算红。
7. **界面**：`chan.call(origin, "命令名", 载荷, 期限)`，期限由发起那件事的一方给一个绝对时刻。vitest 里用 `tests/test-support/chan-fake.ts` 的通道替身。
8. **检查**：只跑改到的那几块测试，交回前 `bash tests/scripts/quick-check.sh`（[DEVELOPMENT.md](DEVELOPMENT.md)）。

### 2.2 加一条 Tauri 命令（只限 monitor 自己的事）

只有 monitor 自己的事才开 Tauri 命令：窗口 · 拉前 · 本机 monitor 配置 · 日志与数据位置 · 重放缓冲 · 本机后端起停与引导 · 通道本身 · 放字节 · 足迹里 monitor 自己的事实。碰后端的一律走 §2.1。

1. `#[tauri::command]` 写在它那一域的模块里（窗口类进 `lib.rs`，开终端进 `launch.rs` …）；要调 Win32 同步 API 的走 `spawn_blocking`。
2. 注册进 `lib.rs::run` 里的 `generate_handler!`。
3. 登记进 `tests/frontend/shell/parity_ledger_tests.rs` 的 `LEDGER`（命令名 · 能力 · 侧 · 类 · 理由）—— Tauri 命令只有这一张表。没登记 ⇒ `parity_ledger` 红（与 `generate_handler!` 两向相等）；登成窗口 · 开终端 · 拉前 · 配置 · 日志 · 重放缓冲这几类、实现却碰到了后端 ⇒ `command_home_registry` 红。
4. 前端只经 `src/frontend/ui/ipc/commands.ts` 的包装调它（全仓只有这一份直接调 `invoke`，`tests/frontend/ui/ipc/commands.vitest.ts` 对拍名字与键名）。
5. 用了 `State<…>` ⇒ 确认那个类型在 `lib.rs` 的 `setup()` 里 `app.manage` 过（消费者从代码 grep：`State<.*Arc<类型>>`）。
6. **检查**：`cargo test --workspace`（在 `src/frontend/shell`）· `npx tsc --noEmit` · dev 模式里真点一次那个入口——State 漏了 `manage` 是运行时 panic，`cargo check` 抓不住。

### 2.3 加一种 jsonl 记录类型

以 claude 新加一种 `type=memory_recall` 记录为例。

1. 后端 `src/backend/agents/claudecode/schema.rs` 的 `JsonlRecord` 加变体（变体名照 Claude 写的 `type` 取，线上名由 `JsonlRecord` 的容器级 `rename_all` 出，不写字段级 `rename`，见规矩 R2；字段一律 `#[serde(default)]`）。这是 Claude 盘上格式的读法，只住这一家的适配层，不导出给界面。
2. `record_of.rs` 决定它翻成哪一类通用记录（形状在 `src/common/cmd-wire/src/sessions/record/mod.rs`：said / reply / retry / title / unread），不进界面的就不出记录（缺 ＝ 不进界面、照占号）。能用已有的类与格表达就不加类；非加不可的新格随格目录金样重写（`record` 在格目录里是冻结的成品，见 IPC-PROTOCOL.md §7），两个前端同拍。
3. 链：带 `uuid` ＋ `parentUuid` 的记录由 `chain.rs` 自动进链（不进界面也进），主线外清单才不会在它这里断；别让它在 `parse_line` 里静默丢（未知 type 抢救成 `CcMonitorUnrecognized`，INVARIANTS §18.1）。
4. 在 `tests/backend/agents/claudecode/parse_tests.rs` 加一条能解析成功的样本、在 `record_of_tests.rs` 加它翻出来的成品。样本只采结构、不采真会话正文。
5. 通用记录的形状变了，`src/frontend/ui/generated/sessions/LineRecord.ts` 一族要重生成：分支上不重打，只在合并树上 `tests/scripts/generated-drift.sh --write` 统一重打（§2.1 第 6 步）。界面 `src/frontend/ui/features/sessions/record/cards/index.ts` 的 `renderMessage` 只按 `t` 与格排版。
6. **检查**：后端 `cargo test`（在 `src/backend`）· `npm test` · 拿一份含这种记录的 jsonl 看显示与折叠。

### 2.4 加一个外观设置项

以在「颜色」分组下加一个 `--info` token 为例。

1. `src/frontend/ui/styles.css` 的 `:root` 加 `--info` 的默认值，引用处换成变量。
2. `src/frontend/ui/theme.ts`：`ThemeConfig` 加 `"info"?: string`，`TOKENS` 加一行（`key` · `cssVar`，数值类带 `unit`）。
3. `src/frontend/ui/settings/panel.ts` 的 `FIELDS` 加一行（`type: "color"`，`group: "color"`），标签走文案表 `copyText("settingsPanel.field.…")`（见 §2.8）。
4. **检查**：设置里看得到这一项、拖色板实时预览、重启后保留。

### 2.5 加一个快捷键

所有快捷键走 `src/frontend/ui/keybindings/` 的派发表：`actions.ts` 的 `ACTIONS` 是唯一的动作表（编辑器 · 持久化 · 派发都照它），`registry.ts` 是派发器。别往 `main.ts` 或功能里加 keydown 分支。

1. 登动作。归某个功能的，登在那个功能自己那份 `features/<f>/*-entries.ts`（`<F>_ACTIONS`，经 `features/<f>/index.ts` 进登记处 `UI_FEATURES`），例（计划页 `P`，`plan-entries.ts`）：

   ```ts
   { id: "app.toggle-plan", label: copyText("plan.page.title"), category: "App", default: "KeyP", available: true, scope: "bare" },
   ```

   `actions.ts` 按功能名把它接进表里那个功能那一格；一个功能的动作在表里分几段的，后几段带格名 `cell`（`ActionCell`），按功能名 ＋ 格名接回。不归哪个功能的（设置 · 缩放 · 命令面板这类）才直接写进 `ACTIONS`。
   chord 按 `registry.ts::normalizeChord` 的规范写：用 `KeyboardEvent.code`，修饰键固定顺序 `Ctrl+Shift+Alt+Meta+<code>`；`scope` 说何时生效（见 `Scope`）。
2. 绑处理函数：功能的在它的 `features/<f>/*-wiring.ts` 里 `dispatcher.bind("<id>", cb)`；公共的在 `main.ts`。
3. 快捷键总览（`?`）里那一行：功能的登在同一份 `*-entries.ts` 的 `<F>_KEYS`（`group` 说进总览哪一组，几个动作并一行的写 `label`），总览按功能名与组名挑；公共的写在 `views/keys-overview.ts`。不登就不进总览（编辑器里照样有）。
4. 冲突检查：`ACTIONS` 里没有别的动作占着同一个 `default`（编辑器里 `whoOwns` 会拒）；单键 chord 在可编辑目标聚焦时自动失效（`isEditableTarget`）。
5. 编辑器与持久化自动从 `ACTIONS` 收敛，用户可以在「设置 → 快捷键」改绑。

汇总处（`actions.ts` · `global-dests.ts` · `main.ts` · `settings/panel.ts`）与照登记拼的公共件（`views/keys-overview.ts` · `overlay-router.ts` · `changed-stream.ts`）写了功能登的 id ⇒ `tests/frontend/ui/public-no-feature.vitest.ts` 红。

### 2.6 改 Tauri capability

用某个 plugin 的 IPC 而 capability 没授权时：

1. cargo build 一次，让 `src/frontend/shell/gen/schemas/acl-manifests.json` 重新生成；
2. 在里面找那个 plugin 的 `allow-*`，看它是否需要 scope；
3. 改 `src/frontend/shell/capabilities/default.json`：

   ```json
   { "permissions": [ "plugin-x:allow-foo" ] }
   ```

   带 scope 的（多数 `default` 是空 scope）：

   ```json
   { "permissions": [ { "identifier": "plugin-x:allow-foo", "allow": [{ "path": "…" }] } ] }
   ```

4. dev 模式实测涉及的调用不再报 `Permission xxx not allowed`。

⚠ plugin 的 `<plugin>:default` 通常不含全部 `allow-*`。独立窗口要关窗得有 `core:window:allow-close`（`core:window:default` 不含），capability 的 `windows` 要列进 `settings` 与 `viewer-*`。

### 2.7 改「起 / 接会话」的命令串

每一条起会话路径交给终端的都只是一行 `ccm [交给 agent 的…] -- [ccm 自己的…]`：那一行只住后端 `src/backend/control/sessions/launch/launch_render/ccm_invocation.rs`（界面经帧命令 `session-open` 要它）。环境、中转地址、身份标记由那台机器上的 `ccm`（`src/backend/control/sessions/launch/ccm/`）在最终 exec 那一处定，别在别处渲。外层容器（建 tmux 会话 / 键进已有 pane）只包这一行。前端零命令串字面量（`eslint.config.js` 的 `singleDoors`：`src/` 生产 TS 的串里零 `tmux <动词> -` / `&&`）；后端生产段除 `ccm` 自己的最终 exec 外零处渲直接起 agent 的命令（`ccm_tests.rs::nothing_but_ccm_renders_a_command_that_starts_an_agent`）。

1. 改后端那一份渲染（缺的选项先在 `ccm` 里加：`wire/ccm_line/argv.rs` 那张表）；
2. 改那一行的字节表（手写期望）：`tests/backend/control/sessions/launch/launch_render/ccm_invocation_support.rs::cells` —— `every_launch_renders_byte_for_byte` 逐字节比，`every_rendered_ccm_line_is_accepted_by_the_ccm_argv` 断每一行都是 `ccm` 自己认的一行；
3. 回归：后端 `cargo test -p backend-control --lib launch_render ccm`（在 `src/backend`）＋ 改了 `ccm` 的行为就跑 `tests/e2e/resume-suite.sh` · `tmux-target-acceptance.sh`（单跑前缀 `bash tests/scripts/session-scrub.sh`，见 [DEVELOPMENT.md](DEVELOPMENT.md) §Rust；这几套用真后端二进制当 `ccm`，先 `cargo build`）。

### 2.8 界面文字

- 新写的界面文字走文案表：TS 用 `src/frontend/ui/copy-table.ts` 的 `copyText(key)`，Rust 用 `copy_text`，文案住 `src/shared/copy/table/` 底下按功能分的各份（各份互不相交，并起来就是那一张表）。只说现在是什么、用户能做什么，不讲演进、不露内部名，一句能说清不写两句。对外拼法是「API key」。
- 改了或加了任何界面 / 报错文字 ⇒ `python3 tests/evidence/copy-verdicts.py --json` 必须 `ok:true`，缺的在 `tests/evidence/copy-verdicts.tsv` 补一行；新词要在 `src/shared/copy/terms.json` 给出处置（`tests/copy/copy-terms.vitest.ts`）。

### 2.9 加跨进程文件

做法见 [IPC-PROTOCOL.md § 加一条协议](IPC-PROTOCOL.md#加一条协议)。要点：放在 `~/.cc-monitor/` 下 · UTF-8 无 BOM · 原子写（临时件 ＋ 改名） · 反序列化容错（`#[serde(default)]`） · 先答它是「真相」还是「缓存」，登记并写清（后端家里的进 `relay_route_core::OWN_HOME_ENTRIES`，界面这一侧的进 `data_paths.rs`；INVARIANTS §2.1）。后端自己的文件：在 `relay_route_core` 加一个 `Decl` 常量（落点 · 状态还是缓存 · 版本与下限 · 读上限）并排进 `OWN_FILES`，写它的模块里用 `Doc::of` 取一个 `const`（读得懂旧版的挂 `upgrade!`），读写都经它（INVARIANTS §2.2）；只经写句柄 `platform::fs::Own` 写（启动时造一次、顺着入口递下去；后端 `src/backend/clippy.toml` 造句柄那一组钉「只许启动入口造」）。

---

## 3. 撤东西 / 改名

### 3.1 撤一条 Tauri 命令或一个 State

以撤掉 `BindRegistry` 与它的消费者之一 `bring_terminal_to_front` 为例：

```bash
cd src/frontend/shell
grep -rn 'State<.*BindRegistry>' src/                        # State 的全部消费者
grep -rn 'app.manage(bind_registry' src/                     # manage 调用（在 lib.rs 的 setup()）
grep -rln 'bring_terminal_to_front' src/ ../ui/ ../../../tests/  # 注册 · 包装 · 调用处 · 测试
cargo test --workspace
```

再同拍改 `parity_ledger_tests.rs` 的 `LEDGER` 与 `src/frontend/ui/ipc/commands.ts` 的包装。撤一个 State 类型时还要找 `.clone()` 交给线程 / 闭包的那几处（`grep -rn '<变量>.clone()' src/`）。漏 `manage` 是运行时 panic，删完要在 dev 模式里把每个会消费它的入口真点一次。

### 3.2 撤一条后端帧命令

从它那个功能的登记处（`registry/<功能>.rs`）里摘掉（`calls!` 表里有它的那一行一起删）、处理 CLI 面（派生的子命令跟着没了，登记行上的 `.stream_only` 跟着那一行一起删）、删界面的调用处与通道替身里的那一格。命令参考与 `BUILD_ID` 同 §2.1 第 6 步，在并进主线的那一处重打。

### 3.3 改跨进程文件的格式（`ps-await` · `ps-registry` · `auto-launch`）

- 写入方（接入块模板 `src/shared/cc.ps1.tpl` · `src/shared/ccm-aliases.sh`，或 Rust 的 `bind.rs` 等）与读取方（serde 结构）同拍改；
- 更新 [IPC-PROTOCOL.md](IPC-PROTOCOL.md) 第 9 节那张表；
- 编码 UTF-8 无 BOM（[INVARIANTS § 3](INVARIANTS.md#3-所有跨进程-json-文件--utf-8-无-bom)），双端原子写；
- 新增字段 `#[serde(default)]`。

### 3.4 删掉或改名一个符号，而散文还提着它

- 散文（文档与注释）点符号写成 `文件.rs::函数名`，不写 `文件:行号`；`doc/` 与源码里的这种地址各有判据核它还在不在。
- 删 / 改名之后，把提到它的每一句话改成现状：说今天是什么、在哪儿。不写「它为什么不在了」。
- 不想让删掉的名字回来 ⇒ 在禁名表 `tests/__fixtures__/retired-names.tsv` 加一行；表里的名字在仓里别处（`CHANGELOG.md` 除外）按整词零命中。

---

## 4. 提交与 PR

1. fork → 分支（`feat/<简述>` / `fix/<简述>`）。
2. 改代码 ＋ 测试 ＋ 文档（照本篇对应的做法）。测试夹具只采结构，不放真会话正文；令牌与钥匙不进日志、不走 argv / env。
3. 本机跑绿再提：`bash tests/scripts/quick-check.sh` 一趟跑完两处 cargo（壳 workspace · 后端）的排版与单测、`npx tsc --noEmit`、整套 vitest 与各类判据（改到手机读的东西时加跑手机那一套），看见 `QUICK: OK` 再提交；后端那棵改到的包顺带跑 clippy（系统钟 · 定时器那几类只有它拦得住），整套 clippy 与 e2e 由 CI 跑。门禁按改动挑格走 `bash tests/scripts/gate-affected.sh`，平时不直接敲 `npm run gate`；各入口跑什么、什么时候跑见 [`tests/scripts/README.md`](../../tests/scripts/README.md)，CI 有哪些 job 以 `.github/workflows/ci.yml` 为准。
4. PR 描述写：解决什么问题（链 issue）· 怎么解决（一句话）· 动了哪些文件 · 手测过哪些路径。
5. 提 PR → 等 CI → review → merge。

CHANGELOG、版本号与 tag 由维护者发版时统一处理，PR 不用碰。
