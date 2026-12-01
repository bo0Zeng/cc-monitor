# 界面（`src/frontend/ui/`）

TypeScript ＋ Vite，原生 DOM，不引框架。界面只排版后端给的成品、收手势、开终端窗口：不判定、不拼命令串、不缓存业务数据（[ARCHITECTURE §2.1](doc/ARCHITECTURE.md)）。

相关清单：壳（Rust）[`src/frontend/shell/README.md`](frontend/shell/README.md) · 后端 [`src/backend/README.md`](backend/README.md) · 手机端 app（Android，Gradle）[`src/mobile/README.md`](mobile/README.md)。下文的路径都相对 `src/frontend/ui/`；每份文件顶上的头注是那一份的说明，这里只指路，不逐文件抄。

## 入口

每个窗口一个入口（理由见 ARCHITECTURE §5「每个窗口一个入口」；名单只在 `vite.config.ts` 的 `input`）：

| 页 | 入口 |
|---|---|
| `index.html` 主窗口 | `entry-main.ts` → `main.ts` |
| `settings.html` 设置窗 | `entry-settings.ts` |
| `viewer.html` 只读窗 · agent 窗 | `entry-viewer.ts` |
| `terminal.html` 单独终端窗 | `entry-terminal.ts` |

四个入口共用的启动件在 `entry-common.ts`（外链的点击代理也定义在这里，设置窗只装这一半）；外链 ＋ 代码块「复制」的全局点击代理在 `entry-render-common.ts`，主窗 · 查看窗 · 终端窗装它（终端窗没有渲染栈，代码块那一半在那里不起作用）。

## 按功能分的文件夹

界面照后端同一套功能名分文件夹：`features/<功能>/`（有哪几个功能照后端登记处的 `FEATURES`，ARCHITECTURE §2.10）。每个功能文件夹里 `index.ts` 是它登进汇总表的那一行，要设置页 · 主窗接线 · 口的再有 `settings-hook.ts` · `mount.ts` · `port.ts`；别的功能只经它的 `public*.ts` 用它。四张汇总表：

| 表 | 住址 | 谁读 |
|---|---|---|
| `UI_FEATURES` | `features/index.ts` | 栏顶入口（`global-dests.ts`）· 快捷键动作（`keybindings/actions.ts`） |
| `SETTINGS_HOOKS` | `features/settings-hooks.ts` | 设置面板 |
| `MOUNTS` | `features/mounts.ts` | 主窗口 `main.ts`（各功能的接线 `features/**/*-wiring.ts`） |
| `PORTS` | `features/ports.ts` | 功能之间要对方的口，主窗 · 查看器窗 · 设置面板起步时各装一次 |

会话那一块最大（`features/sessions/`）：会话流管线与排版在 `record/`（`render-stream-record.ts` → `record-timeline.ts` 按 `seq` 二分插入 → `stream.ts` → `render.ts` · `md-view.ts`；卡片在 `record/cards/`；视口外不渲染的 `skeleton-view.ts` · `live-window.ts` · `height-estimate.ts`；主线外折叠 `branch-fold.ts`），tab 那一层是 `tabs.ts`（`TabManager`）· `tab-store.ts` ＋ `tab-router.ts`，起会话在 `launch/`，终端在 `terminals/`，历史在 `history/`，agent 窗 · 并排监控在 `views/`。

## 公共件

`features/` 以外的界面件是公共的，逐份登在 `tests/test-support/ui-public.ts`。常用的几处：

| 用途 | 文件 |
|---|---|
| 对后端只有两个动作 | `call` / `subscribe` 的客户端是 `src/comms/inward/chan.ts`；`origin` 的判定只在 `ipc/origin.ts`；Tauri 命令只经 `ipc/commands.ts` 调（全仓唯一直接 `invoke` 的地方）；线上来的 JSON 只在 `ipc/decode.ts` 解（本地 · 会话存储里的只在 `local-storage.ts::parseStored`），回包照生成类型在各 `*-reads.ts` 用；「那台某样东西变了」只经 `events.ts` 订（主窗口 `bindEvents` · 别处 `subscribeTopics`） |
| 界面状态 | `app-store.ts` 的 `Slice` 是唯一的 pub-sub 原语；overlay 视图的开关在 `overlay-router.ts` |
| 视图 | `views/`（命令栏 `command-bar.ts` · 快捷键总览 `keys-overview.ts`）；别的视图住各自的功能文件夹 |
| 设置窗 | `settings/`（`router.ts` 分页；各功能的设置页经 `SETTINGS_HOOKS` 接进来） |
| 组件 | `kit/`（按钮 · 菜单 · 弹层 · 提示 · toast …，每件配一份 CSS 模块） |
| 快捷键 | `keybindings/`（`actions.ts` 是动作清单的唯一源头，`registry.ts` 派发与弹层栈） |
| 文案 | `copy-table.ts`：对外文案的唯一取文口，表住 `src/shared/copy/table/` 底下各份（各份互不相交，并起来就是那一张表；键必须是字面量） |
| 出错上屏 | `backend-errors.ts`（收壳的 `monitor-error` 事件，照那一句弹 `kit/toast.ts`） |
| 本地存储 | `local-storage.ts`（键一律前缀 `cc-monitor.`，INVARIANTS §14） |
| 生成物 | `generated/`（Rust 类型经 ts-rs 导出，勿手改；各分支不重打，并进主线的那一处 `npm run gen:types` 重生成） |
| 样式 | `styles.css` · `styles/`（全局 token 与布局）· 组件旁的 `*.module.css` |

## 要加什么去哪

| 要加 | 去哪 |
|---|---|
| 一个功能 | ARCHITECTURE §2.10「加一个功能要动哪几处」 |
| 新的记录类型 / 卡型 | 后端先判好卡型（[CONTRIBUTING §2](doc/CONTRIBUTING.md)），界面在 `features/sessions/record/cards/` 下加排版 |
| 新的设置项 | [CONTRIBUTING](doc/CONTRIBUTING.md) 的设置项那一节 |
| 新的全局快捷键 | [CONTRIBUTING §2.5](doc/CONTRIBUTING.md) |
| 调一条后端命令 | 经 `chan.call(origin, op, payload)`；回包解码写在对应的 `*-reads.ts` |
| 调一条 Tauri 命令 | 只在 `ipc/commands.ts` 里加一个包装 |

界面相关的不变量：§12（alert 不算错误反馈）· §13（浮层真挂 `document.body`）· §14（本地存储键前缀）· §21（启动重放贴底不抖）· §25（行投递至少一次，按 uuid 累积的模块自行幂等）。全集在 [INVARIANTS.md](doc/INVARIANTS.md)。
