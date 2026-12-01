# `tests/scripts/` 目录

| 脚本 | 作用 |
|---|---|
| [`run.ps1`](run.ps1) | 自动注入 MSVC dev shell 环境后跑 tauri 命令 |
| [`gate.sh`](gate.sh) | 全量门禁，格的唯一名单：各格跑一遍，末尾只吐一行 `GATE: OK` / `GATE: PARTIAL` / `GATE: FAIL …`；`GATE_ONLY=<格>` 只跑点名的（CI 的 Linux job 这么调它）。平时经 `gate-affected.sh` 挑格跑，全量只在打发版标签前经 `gate-affected.sh --full` 跑一趟；它故意不提供 `--commit` 开关 |
| [`assert-coverage-floors.mjs`](assert-coverage-floors.mjs) | 逐文件覆盖率地板 + 0% 文件递减棘轮（聚合阈值看不见单模块归零） |
| [`re-embed.sh`](re-embed.sh) | `BUILD_ID` bump 的同拍步骤：把内嵌的那几份后端字节重编并铺回落点，全仓唯一的产字节配方。musl 那两份：`release.yml` 产字节那一步与门禁 `muslbuild` 那一格都调 `--build-only`（只编不铺）；本机那几份（本机后端 · 文件窗口）：`--native` 编铺并自检，发版 Windows job 调 `--stage-native`、Linux job 调 `--stage-filewin`（只编只铺）；`--check` 只问盘上的字节与源码对不对得上，`--clean` 删落点 |
| [`quick-check.sh`](quick-check.sh) | 交门禁之前的那一圈（不拿门禁锁、不代替门禁）。恒跑便宜的：两棵 Rust 树的排版 · tsc · 门禁里只读盘上文本的那几格（经 `gate.sh` 的 `GATE_ONLY`）· 后端那棵改到的包跑 clippy · 末尾核生成物（`generated-drift.sh`）。重的四段（后端 · 壳两棵整套 `cargo test --lib` · 整套 vitest（逐条耗时另存 `.build/quick-check/vitest-times.json`）· 手机那一套）照 `gate-affected/map` 挑：相对起点（`base.sh`）改到的路径挑上那一段对应的格才跑 —— 前三段扫全仓、表里恒跑，手机那一段按改动挑；worktree-ro 一段（`worktree-ro.sh`，要 bwrap · strace）判挑上的 shell · backend · vitest 那几段有没有往仓工作树里写；轻的三段同样照挑：win-check 只在两棵 Rust 树的编译组挑上时跑、devsched-line 只在 devsched 那格挑上时跑、rest 只在它包的格挑上时跑（里面每一步也照它那一格）；static 恒跑，末了一步 map-known（`plan.py --unknown`）判表认识仓里每一条被跟踪的路径；表不认识的 · 找不到起点 ⇒ 全跑；跑没跑、为什么逐段印出。测试一律在 `.build/` 下的一次性沙箱里跑（每一步经 `session-scrub.sh` 摘掉会话变量，再换 HOME 与 TMUX_TMPDIR）。「加了子命令要打版本号」那一条单列成「待打版本号」，不算红。`--plan` 只印跑不跑，`--only <段>` 只跑那一段，`--segs` 印开发调度的分段清单（挑上的重段各带要的能力 · worktree-ro · 挑上的 rest · 每趟都列的 static 与挑上的 win-check（照环境声明的能力在编译机上跑）· 挑上的只本机的 devsched-line）；直接敲、PATH 上有 devsched ⇒ 照这份清单交给 `devsched --segs`，各段各挑各的台，末行照旧 `QUICK:`（整趟被套进 `devsched -- …` 也照样交，调度当场退 2 说别套）；在作业外 `--only <段>` 也交给调度（清单只那一段的一行），`--only <段>` 在作业里或没有 devsched 才原地跑；交出去的段清单退出时都删（Ctrl-C 也删）。一段在编译机上红了，整份记录随结果回来，写在本机那一段说的「整份输出」同一个路径。后端 · 壳两段经 `test-shards.py` 跑；vitest 照它算出的段数切成 `vitest-1..N`（各 `--only vitest --shard <i>/<N>`，那一段的整趟记录 `<时刻>-vitest-<i>.log`），作业外 `--only vitest` 交这几行、带 `--shard <i>/<N>` 只交那一行 |
| [`test-shards.py`](test-shards.py) | 测试按历史耗时切，切法只这一份：`cargo <树> <耗时表>` 编一回之后照这台这棵树上一回各测试程序的耗时（表的路径由调用方给：快检 · worktree-ro）分组并起、输出照 cargo 的样子，量不到 ⇒ 一回 `cargo test`；`segs <记录目录> vitest` 照本机近 5 份整趟记录里 vitest 的墙钟中位算段数（⌈中位 ÷ 300 s⌉，至多 4，读不到 ⇒ 1）；`plan <表> <程序名…>` 只印分组。不跨台分 cargo 测试：调度不在段间递产物，各台树路径不同 |
| [`test-fails.py`](test-fails.py) | 认一份测试输出里的各条失败，只这一份：cargo · vitest 的单条失败、vitest 整份文件载不进来 · 未处理错误、cargo 一个包编不过 · 测试程序被信号杀；一条一行 `<ro\|->` 加名字（名字带错误头一行）。快检红了先印它认出的、`worktree-ro.sh` 照它分「写仓」与「别的红」 |
| [`node-modules-ready.sh`](node-modules-ready.sh) | 这棵树的 `node_modules` 没装好 ⇒ `npm ci`，判与补只这一份：装好了只认 npm 装完写的 `node_modules/.package-lock.json` 在、且不比 `package-lock.json` 旧（新树 · 送去编译机的树不带它；lock 加了依赖也重装）；快检要 node 的那几步之前、门禁 tsc · npm · coverage 有一格要跑时都调它。同一棵树几路同时跑时在树里一把 flock 底下一次一个装 |
| [`session-vars`](session-vars) | 会话继承来的环境变量表，全仓只这一张：Claude Code 与 Codex 的 · tmux 的 · cc-monitor 自己的（连 cc-bus）· 上游与代理的；族里照留的判据输入（`CCM_E2E_*` · `CCM_SHOTS_*` …）以 `!` 标出。`session-scrub.sh`（`gate.sh` · `sandbox-env.sh` · 手机台架照它的 `--list`）与 `src/common/test-home`（测试二进制起来时）读它 |
| [`session-scrub.sh`](session-scrub.sh) | 摘掉表里的变量再起命令：`heavy.sh` 每个出口、`quick-check.sh` 每一步都经它，于是经它们跑的一切测试与门禁都看不见外面会话的配置目录 · tmux · 真端口 · 上游；`--list` 只印这一刻会摘哪几个 |
| [`base.sh`](base.sh) | 「这棵树自己改了哪些」的起点：HEAD 与分支上游（没设上游就 origin/main，再没有就 main）的 merge-base。quick-check 挑段、gate-affected 挑格都用它 |
| [`tree-facts.sh`](tree-facts.sh) | 树况：编译机上的树只有送去的源码、没有 `.git`，作业里的脚本与判据要的 git 事实（起点 · 相对起点的改动 · 文件清单 · 索引 · HEAD 的树 · 没提交的 `.gitignore`）由它在本机问一次，写进树根的 `.ccm-tree/`（`.gitignore` 挡着、随源码送过去）。作业外调它 ⇒ 问 git、写好；作业里调它 ⇒ 只认往上头一个带 `.ccm-tree/` 的目录、不问 git，找不到退 2。都把仓根印在标准输出上：快检 · 门禁入口 · 门禁 · 生成物漂移 · worktree-ro · 可执行位一开头都调它 |
| [`tree_facts.py`](tree_facts.py) | Python 这一侧读树况只这一份：`files(根)`（文件清单）· `staged(根)`（索引里的路径）；读不到抛 `Missing`，那一句说先跑 `tree-facts.sh`。worktree-clean · release-ruler · third-party-notices 照它取 |
| [`cargo-jobs.sh`](cargo-jobs.sh) | cargo 并行数只这一处算：外面设了 `CARGO_BUILD_JOBS` 照它，没设 ⇒ 4 与本进程可用核数（认亲和）取小。快检 · 打号 · 门禁入口照它 |
| [`bless-golden.sh`](bless-golden.sh) | 重打金样的唯一入口：金样判据只比不写，红时把现打的那份落在 `.build/golden/<仓相对路径>`（`tests/backend/golden.rs`）；对过之后跑它，逐份拷回仓里原处 |
| [`generated-drift.sh`](generated-drift.sh) | 生成物有没有落在提交外：每个 `generated/` 目录下与 HEAD 不同或 HEAD 里没有的文件逐份印出、退 1（HEAD 的树读树况，不问 git）。quick-check 末尾与门禁 `generated` 格调它，有一份就判红（cargo test 现写生成物：写了没提交的只在这棵工作树里对得上） |
| [`worktree-ro.sh`](worktree-ro.sh) | 测试不往仓工作树里写：bwrap 把仓只读挂载（只放开跟踪着的 `.gitignore` 挡着的 · `generated/` 下跟踪着的每一份），在 strace 底下跑两棵树的 `--lib` 测试（经 `test-shards.py`，耗时表在 `.build/worktree-ro/test-shards-<段>.tsv`）与整套 vitest，写了又删 · 吞了错也认得出；退出 1 有写仓（点名路径与测试）· 2 判不了 · 3 别的红挡着。「跟踪着」读树况（`tree-facts.sh`），「`.gitignore` 挡不挡」拿一个空的 git 目录只当匹配器问：跑它的那台要有 git 程序，不要这棵树的 `.git`。快检里是 worktree-ro 那一段（只判挑上的那几段；跑它的那台要有 bwrap 与 strace），门禁里不跑 |
| [`gate-affected.sh`](gate-affected.sh) | 跑门禁的唯一入口，默认按改动挑格：`git diff <基>...HEAD`（基默认取 `base.sh`，`--base` 可指）改到的路径照 [`gate-affected/map`](gate-affected/map)（路径 → 格组，每行带理由）挑格，挑格那一半是 [`gate-affected/plan.py`](gate-affected/plan.py)（`--dry-run` 只印计划；表与 `gate.sh` 对不上就停）。三档开关各挑什么见它的头注；推送与打标签时在哪棵树里跑哪一档、哪种记录够推、哪种够打标签，步骤只写在 [`src/doc/RELEASING.md`](../../src/doc/RELEASING.md) §2。只改了版本号那几行的文件不算改动（plan.py `--base`）；计划另印 `PLAN-WIN11:` 一行，说这一版要不要做 Windows 真机手测（表里的 `win11` 标注）。门禁锁在本机拿（不进子进程）：PATH 上有 devsched ⇒ 把 `gate.sh --segs` 印的清单交 `devsched --segs`；没有 ⇒ 经 `heavy.sh`（摘会话变量）跑 `gate.sh`，拿到锁时负载高于核数 × 0.6 就串跑。挑格的裁决恒是 PARTIAL，末行 `AFFECTED: OK` / `AFFECTED: 红`；`AFFECTED: OK` 时在判的那个提交上记一条本机门禁记录（git notes `refs/notes/ccm-gate`，不推远端：种类 · 补丁档跑过的格 · Win11 要不要），`--recorded <提交>` 读它，`--recorded <提交> --check-push` 判它够不够推（push-candidate.sh 只看这个退码） |
| [`heavy.sh`](heavy.sh) | 重活（cargo 编测 · gradle · 截图台架）一律经它跑（快检 · 门禁不经它：它们自己分段交调度，经它就套进了 `devsched -- …`）：起命令前经 `session-scrub.sh` 摘掉会话变量；PATH 上有 devsched ⇒ 交给开发调度（派哪、怎么排由它定），已在调度的一趟作业里（`DEVSCHED_JOB`）⇒ 直接跑；都不是 ⇒ 每份一个 `systemd-run --user --scope`、封顶内存，同时最多 `HEAVY_SLOTS` 份、多的按先来后到排队（排最前的那一个才去问槽位）；已经在一份重活里面（外层经它跑的）就直接跑，不再排槽位。没有 `systemd-run --user` 的机器（CI · Windows · 没有 user session）不封顶、直接跑，并说一声 |
| [`push-candidate.sh`](push-candidate.sh) | 推送：`w8/<名>` 强推到候选分支 `next` → 用 `gh` 等 CI 跑完 → 全绿才在主工作树上把 `main` 快进过去并推；有红就停、印红的 job 与失败日志，`main` 不动；推之前先跑 `dep-advisories.mjs`，判的是要推的那个提交里的锁；那个提交上没有本机门禁绿过的记录（trust-ci · affected · patch · full）就拒推；next 早已是这个提交时认它上面那一趟 CI，没绿就 `gh run rerun --failed` 再等 |
| [`dep-advisories.mjs`](dep-advisories.mjs) | 依赖漏洞判据：两份 `Cargo.lock` 与 `package-lock.json` 里从 registry 来的包批量问 OSV，随产品发的包有修复版、又没登在豁免表 [`dep-advisories-waived.txt`](dep-advisories-waived.txt)（一行「包 编号 为什么碰不到」，死行也红）⇒ 红；不再维护 · 无修复版 · 开发依赖只印；OSV 问不到 ⇒ 判不了，不当通过。要联网，不进 quick-check，`push-candidate.sh` 推之前调它（`--rev <提交>` 读那个提交里的锁） |
| [`bump-build-id.sh`](bump-build-id.sh) | 发版时打版本号的机械那一半：改 `src/backend/common/id.rs` 的 `BUILD_ID`；子命令集变了就把指纹历史表（只留上一版 ＋ 当前版两行）最老那行删掉、追加新行（新行取自指纹那条红时印的 `NEW-ROW`）。下一步是 `re-embed.sh` |
| [`xvfb-free.sh`](xvfb-free.sh) | 起一台私有 Xvfb：在 `:100–:899` 里挑空号、按 X 的老规矩建 `/tmp/.X<n>-lock` 占住（门禁的网络命名空间里外都认得），号由 Xvfb 写在标准输出第一行；`release <n> <pid>` 收场。文件窗口台架与截图工具共用 |
| [`apt-install.sh`](apt-install.sh) | CI 上装 apt 包的唯一写法（两份 workflow 每一处都调它）：每趟 update / install 套 `timeout`、apt 下载带重试、一趟没成歇一下再来、最多 3 趟；调它的那一步自带 `timeout-minutes` |
| [`release-notes.mjs`](release-notes.mjs) | GitHub Release 的正文生成器：从 `CHANGELOG.md` 里本版那一段生成正文，`release.yml` 三处发布步骤（Windows · Linux · 手机）都用它；`--check` 只验不写，门禁 `release-gate` 那一格调它 |
| [`win-vitest.sh`](win-vitest.sh) | 在 Win11 虚拟机上跑一棵树的前端 vitest（与 CI 前端那一格同一条 `vitest run`），带过去的是那棵树 HEAD 的整棵 tree；末行 `WIN-VITEST: 绿 / 红`。手跑台：门禁与 CI 里不跑，发版前照 RELEASING §1 跑 |
| [`win-shell-ipc.sh`](win-shell-ipc.sh) · [`win-shell-ipc.mjs`](win-shell-ipc.mjs) | 真壳里界面交原样字节到壳的判据：在 Win11 虚拟机的真 WebView2 里起发版那一形的 monitor，照界面那一处调 `attach_stage`；末行 `WIN-SHELL-IPC: 绿 / 红`。手跑台（要虚拟机的交互会话），`PLAN-WIN11: 要` 时发版前跑 |
| [`gen-kotlin-wire.mjs`](gen-kotlin-wire.mjs) | 手机那一侧的线上类型（Kotlin）的生成器：读 ts-rs 导出的声明与各功能的 `TypedCommands.ts`，写 `src/mobile/core-wire/…/wire/gen/`。重打只在合并树（`generated-drift.sh --write`，合并分支名登在 `tree-facts.sh`），开发分支不提交它的产物 |
| [`third-party-maven.tsv`](third-party-maven.tsv) | 手机 `:app` 进发布包那一档 Maven 依赖的许可表（`third-party-notices.py` 读）：坐标与 `src/mobile/app/gradle.lockfile` 的 releaseRuntimeClasspath 两向相等，多一行少一行都生成失败 |
| [`pe-imports.mjs`](pe-imports.mjs) | Windows 程序导入表检查：自己解 PE 读普通导入与延迟导入的 DLL 名，导入了 C 运行库（`VCRUNTIME*` · `MSVCP*` · `api-ms-win-crt-*`）就退 1、点名哪一份导入了哪个。`release.yml` Windows 那一 job 发版前对三份 msvc 程序跑，门禁 `winlink` 那一格对本机交叉编的两份跑 |
| [`third-party-notices.py`](third-party-notices.py) | 第三方许可声明的生成器：用 cargo-about（版本钉在脚本里，没有就装进 `.build/tools`）与 `node_modules/` 生成仓根 `THIRD-PARTY-NOTICES.txt`（随安装包与 Release 分发）和 `tests/evidence/third-party-not-shipped.txt`；`--check` 只验不写，`release.yml` 发版那一趟调它；加删依赖后重跑一次再提交（门禁 `release-gate` ⑰ 两向核） |
| [`third-party-about.toml`](third-party-about.toml) | 上面那个生成器给 cargo-about 的配置：收哪几种许可 · 按哪几个目标平台收依赖 · 不收开发期依赖 |

跑法与射程都在各脚本自己的头注里。

## 分层：哪一层跑哪些判据

| 层 | 入口 | 跑什么 | 不在这一层 |
|---|---|---|---|
| 写的时候 | 增量编 ＋ 只跑改到的那几块（`cargo test --lib -- <模块>` · `vitest run <文件>`） | 改到的那几条 | 其余一切 |
| 交回前 | `quick-check.sh` | 两棵树排版 · tsc · 只读盘上文本的那几格 · 两棵树整套 `cargo test --lib` · 整套 vitest · 两棵树改到的包的 clippy · 凭据 crate 的 harden 档 · 测试有没有写仓（worktree-ro）· 生成物没提交；改到两棵 Rust 树的编译组才加两棵树的库在 Windows 目标上的 `cargo check`（win-check）；改到手机读的东西才加 ktlint · detekt · 手机 JVM 单测；其余各格照挑（rest） | e2e · 门禁里要整棵再编一遍的编译格（`winlink` · `deadcode` 一类）· 设备测 |
| 推候选分支前（步骤见 RELEASING §2） | `gate-affected.sh --trust-ci` | 恒跑的便宜格 ＋ 被改到的本机才有的格（改了 `src/mobile/` 就含 `android-device`）＋ 被改到被测对象的 e2e 套件 | CI 会跑的格 |
| 发补丁版前 | `gate-affected.sh --patch` | 相对上一版标签改到的格 ＋ 恒跑的格（升成全量时同下一行） | 没改到的格 |
| 发次版本及以上前 | `gate-affected.sh --full` | `gate.sh` 每一格，含 `android-device`：模拟器上的设备测（androidTest，见下） | 只能手跑的那几样 |
| CI | `.github/workflows/ci.yml` | 两棵树 cargo · clippy · vitest · 覆盖率 · e2e · 手机 JVM 单测与 release 构建 · Windows 真测 | 设备测（runner 上没有 KVM 模拟器） |
| 只能手跑（登记着理由） | 各自的入口 | `RustTransportTest`（要一台私起的 sshd，冒烟台架 `tests/mobile-smoke/rig.sh`；不给 `sshHost` · `sshKey` 就整份跳过）· `f40-suite` / `graylight-suite`（要 Xvfb 上真开着的窗口，只经 `tests/e2e/tier2-rig.sh` 在沙箱 HOME 里跑）· Win11 那三样（`win-vitest.sh` · `win-shell-ipc.sh` · WebDriver 冒烟 `tests/e2e/tier2/`，要虚拟机）· 容器台架 `tests/e2e/local-backend-container/` · 速度台 `tests/benches/`（读数，不进门禁）· 截图台架 `tests/shots/run.mjs`（发版前与合并时手跑） | — |

**设备测那一格（`android-device`，10-11 起）**：经 `tests/mobile-smoke/emu.sh` 起一台无头 KVM 模拟器（自己一个 `systemd-run --user --scope`，MemoryMax 10G，不设 MemoryHigh，不占 heavy 的槽位；adb 用私有端口，不碰本机正在跑的 adb 与真手机），
跑设备测唯一的入口 `src/mobile/scripts/android-test.sh`（gradle 一律 `--no-daemon`：先装上 app、`pm clear` 清它的数据 —— 退出码 0 且回 `Success` 才往下跑，清不掉就红；
所以「从没连过服务器 ⇒ 落在服务器列表」那一支每趟都走得到），收场关模拟器。AVD 默认建在这棵树的 `.build/android-device/avd`，`GATE_ANDROID_AVD_HOME` 可指别处（要 SDK 里装着 `emulator` 与 `system-images;android-36;google_apis;x86_64`）。
没有 `systemd-run --user` 或 KVM 的机器上这一格按红记（判不了 ≠ 绿）。

**按墙钟判的上限只有一个数**（10-11 起）：测试里「等多久算挂了」一律是兜底的 300 秒 —— Rust `guard_core::wall::CEILING` · TS `tests/test-support/wall-ceiling.ts`（vitest 的 `testTimeout` / `hookTimeout` 就是它）· Kotlin 测试源里的 `WALL_CEILING_MS` · e2e 的 `$WALL_CEILING_S` 与 `wall_until`（`tests/e2e/sandbox-env.sh`）。
判快慢的改计步数 / 计调用次数 / 注入钟（假定时器、虚拟时间），真要看速度的进速度台、不进门禁；要分「自己回来」与「挂住被掐」看退出码，不看用了几秒。
判据 `tests/common/guard-core/wall_ceiling_tests.rs` 扫门禁跑的测试源，别处写数字期限就红，例外逐条登记理由。

**会话变量**：在 Claude Code 会话或 tmux 里起的 shell 继承着 `CLAUDE_CONFIG_DIR` · `TMUX` · `TMUX_PANE` · `CCM_*` 等，单跑测试只换 HOME 时会读到真号的状态。
表只在 `session-vars` 一处，枚举环境的只有 `session-scrub.sh`：经 `heavy.sh` / `quick-check.sh` 起的命令先经它摘掉；`gate.sh` · e2e 的 `sandbox-env.sh` · 手机台架的登录口照它的 `--list` 摘；测试二进制起来时 `src/common/test-home` 再按同一张表摘一次（`HOME` 是真家或没设 ⇒ 都摘；给了别的家 ⇒ 摘指向那个家以外的绝对路径，只换了 `HOME` 的手工跑也摘得掉 `CLAUDE_CONFIG_DIR`）。
`TMUX_TMPDIR` 不在表里：摘掉只是回到默认那台，私有的那个由调用方给（quick-check 的沙箱；门禁换掉 `/tmp/tmux-<uid>`，并自己 unset 它）。
抓依赖用的代理走各工具自己的配置（`CARGO_HOME` 下的 cargo 配置 · `npm_config_proxy` · `gradle.properties`），通用的 `HTTP(S)_PROXY` 一族照摘。

**起点**（`base.sh`）：「这棵树自己改了哪些」= HEAD 与分支上游的 merge-base。施工分支从合并用的分支开时带上游
（`git worktree add --track -b <分支> <目录> <合并用的分支>`，或事后 `git branch --set-upstream-to=<合并用的分支>`）⇒ 只算这条分支自己的提交，不必先合 main；
没设上游 ⇒ 对 origin/main（合并用的分支上别的分支的改动也算进来，只会多跑、不会漏跑）。合并用的分支自己不设上游，对的就是 origin/main。

**快检里的静态格**：门禁里只读盘上文本、合计十来秒的那几格进快检（名单只住 `ci.yml` 的 `static-gate` 那个 job 的 `GATE_ONLY`，快检读它、经 `gate.sh` 跑同一份命令）。
不进快检的：`worktree-clean`（快检本来就跑在没提交的树上）· `audit`（要联网）· `tmux-default` 与 `ccbus-twophase`（要起真进程）· 编译类各格；
Windows 目标的 `cargo check`（`winchk` · `winchk-backend`）在快检里是 win-check 那一段，只在两棵 Rust 树的编译组挑上时跑；链接与死码（`winlink` · `deadcode` · `deadcode-backend`）要整棵再编一遍，一格几分钟，留给 gate-affected。

门禁那几份（`gate-affected.sh` · `heavy.sh` · `push-candidate.sh`）共用一个状态目录 `GATE_STATE_DIR`（默认 `${XDG_RUNTIME_DIR:-/tmp}/cc-monitor-gate/`）：门禁锁 `gate.lock` · 槽位 `heavy-slots/` · 推送失败日志 `logs/`，几棵工作树共用同一把锁。私人扫描（`gate-affected.sh` 末一步、`push-candidate.sh` 推之前）的脚本与词表不进仓，只认 PATH 上的 `private-scan.sh`：找不到时门禁开跑前就停（没判的不许说绿），推送拒推。

PowerShell 别名块的模板是 `src/shared/cc.ps1.tpl`（不在本目录；后端编译时 `include_str!` 进去）：设置里装别名块时把它（`__ccm_bind` 自动打开 monitor · 窗口标签 ＋ 带标签的 `ssh` · 接上别名文件）写进用户 `$PROFILE` 的 `# === cc-monitor BEGIN === ... # === cc-monitor END ===` 块内。

---

## run.ps1

### 用途

Tauri 在 Windows 上要靠 MSVC link.exe / cl.exe 编译 Rust 后端。如果当前 PowerShell 没注入 vcvars，会出现各种诡异错误（最常见：链接到 Git Bash 的 GNU coreutils 假冒 link，崩在链接阶段）。

`run.ps1` 通过 `vswhere.exe` 自动定位 MSVC 安装位置，调 `Launch-VsDevShell.ps1` 注入 PATH/LIB/INCLUDE，然后跑 tauri 命令。

### 用法

```powershell
powershell -NoProfile -File tests\scripts\run.ps1 [dev|build|check|clean]
```

| 子命令 | 等价于 |
|---|---|
| `dev` | `npx tauri dev`（弹 1100x800 窗口，HMR） |
| `build` | `npx tauri build`（产 msi + nsis + exe） |
| `check` | `cargo check`（不编 release） |
| `clean` | `cargo clean`（清仓根 `.build/shell/`） |

### 前置依赖

- **Visual Studio Build Tools 2022** + **VCTools workload**（提供 link.exe / cl.exe / Windows SDK）
- `vswhere.exe` 默认在 `C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe`（VS 安装时自动放）

脚本会在缺失依赖时抛错并提示安装。

### 工作原理

```powershell
1. vswhere.exe -latest -requires Microsoft.VisualCpp.Tools.HostX64.TargetX64
   → 找到 MSVC 安装路径，比如 D:\Microsoft Visual Studio\2022\BuildTools

2. & "<install>\Common7\Tools\Launch-VsDevShell.ps1" -SkipAutomaticLocation -Arch amd64
   → 注入 PATH / LIB / INCLUDE / INCLUDE 等环境变量到当前 PS session

3. Set-Location <repo root>
4. npx tauri $Cmd
```

详 [`src/doc/DEVELOPMENT.md`](../../src/doc/DEVELOPMENT.md)。
