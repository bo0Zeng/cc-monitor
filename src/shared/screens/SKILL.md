---
name: ccm-screens
description: 用 cc-monitor 的远程屏幕查看、点击、输入文字，按用户录制的操作回放，回放受阻后继续完成。某台机器上的 ccm 后端开一块虚拟屏幕，图形程序（桌面程序、浏览器、模拟器）运行在上面；用户可以在 cc-monitor 的屏幕视图中随时查看、随时接管；agent 用 `screen-*` 命令按「观察 → 操作」循环工作。用户接管、操作一段后交还控制，后端把这段操作记录成可回放的 `steps.json` 和带参数的 `sop.md`。适用场景——「在屏幕上点一下 / 输入文字 / 截一张图」「把用户录制的那段操作再做一遍」「回放受阻了」「把这段操作保存成长期 skill」「在自己的代码仓库里找到这个控件」「打开屏幕并配一个操作者、给它派一项任务」「作为这块屏幕的操作者，完成后如何汇报」。
---

# ccm-screens：远程屏幕的观察与操作

命令都是 `ccm -- --<命令>`，请求参数是 JSON，从 stdin 读取（或用 `--args-b64`），输出一行 JSON。每条命令都带 `machine`（本机写 `"<local>"`，其他机器写机器名）与 `screen`（屏幕名）。各命令的请求参数、响应与错误码以 `ccm` skill 中的 `screens.md` 为准，本文只讲用法。

## 1. 观察 → 操作

按轮次循环：

1. `screen-look {machine, screen}`：返回整屏截图的路径（只返回路径，需要看图时再读取该文件）、当前是否有用户接管、使用哪种适配方式，以及一份控件清单。清单每行一个控件：`#编号 角色 「名字」 [x,y,w,h] 标记…`，按窗口分组，只列出可交互或带名字的控件。
2. 能用编号就用编号：`screen-act {machine, screen, target: "#3", action: {do: "click"}}` 点击 3 号控件的中心。没有编号可用时（画布、游戏）才给坐标：`action: {do: "click", x, y}`。
3. 操作后读 `screen-act` 响应中的效果（它已等待画面稳定，最多 3 秒），不必每次重新截图：
   - `changed`：画面发生变化的区域外框 `{x, y, width, height}`；`null` 表示本次操作未引起画面变化（多半是未点中，或程序尚未响应）。
   - `focus`：焦点所在的控件，即清单中对应的一行（带编号，可直接用作下一次的 `target`）；画布类适配或无焦点时为 `null`。
   - `settled`：`false` 表示到达等待上限时画面仍在变化（动画、加载），外框是该时刻的比较结果；需要等待画面稳定时用 `screen-wait {until: {until: "stable"}}`。
   无法确定时（画布、外框不在预期位置、需要看清具体文字），再调用 `screen-look`。

操作类型：`click`（`button`、`double`）、`drag`（`x,y` → `to_x,to_y`）、`scroll`（`down`、`steps`）、`keys`（按键组合，如 `ctrl+a`、`enter`）、`type`（`text`）。

适配方式：
- `atspi`：Linux 原生程序、GTK、Qt、WebKitGTK、Chromium 系程序都有控件树（`screen-launch` 启动程序时已打开无障碍开关）。
- `canvas`：游戏、GL 画布没有控件树，清单为空，只能依据截图判断、按坐标点击；点击后再看截图确认。
- `canvas+ocr`：目标机器安装了 `tesseract` 时，清单中是识别出的文字（角色为 `text`），可以按编号点击文字。

**用户接管时**：`screen-act` 返回 `held_elsewhere`，没有任何输入发送到屏幕上；`screen-look` 仍可正常查看。等用户交还控制后再操作，不要反复重试。

## 2. 用户录制的操作：`sop.md` 与 `steps.json`

用户在 cc-monitor 中接管屏幕、操作几步并交还控制后，后端在屏幕所在机器上写出一份录制，并向该屏幕操作者会话（无操作者时为打开屏幕的会话）的输入队列投递一条消息，附两个文件的路径。`screen-hands {machine, screen, n?}` 列出该屏幕的录制（序号、步数、参数名、两个文件的路径、投递对象）。

- `sop.md`：开头是 skill 格式的头部（`name`、`description`），一句话说明做了什么（「猜测：」之后的内容由后端推断，需自行核对），一张参数表（名称、录制时的值、所在步骤），以及按控件名称描述的步骤，每步一行。无法识别控件的步骤写作「按画面位置」，并附一小块截图。
- `steps.json`：每一步的窗口、目标的几种定位方式（选择器、被测程序自带的标记、锚点文字、模板图、相对窗口的比例坐标）、操作、效果与等待。

**确认参数**：用户输入的文字、选择的条目默认都是参数（`{名}`）。先查看参数表，确认本次要替换成什么值；未说明的目标沿用录制时的值。

**回放**：`screen-replay {machine, screen, hands: <n>, params?: {名: 值}, from?, until?}`。
- 全部完成时返回 `done`。
- 某一步找不到目标，或找到多个目标时，停止并返回 `stuck`：包括步骤序号、原因（`not_found`、`ambiguous`）、当时的截图、控件清单与最接近的候选。它不会去点击其他位置。
- 用户接管时，等用户交还控制后继续；一直未交还时返回 `paused` 与步骤序号。
- 回放受阻（`stuck`）之后：依据 `sop.md` 中该步的含义以及当时的截图与候选，自行用 `screen-act` 完成这一步，再用 `screen-replay {from: <下一步>}` 继续回放。界面上控件被重命名的，候选里多半就有它。

**保存成长期 skill**：需要反复执行的操作，复制一份 `sop.md`，修改 `name`（建议 `screen-app-<程序名>`）与 `description`，把步骤改写成通用描述，再经 cc-monitor 扩展页（assets）安装到目标机器。以后操作该程序时一并加载它。

## 3. 在自己的代码仓库中定位控件

后端不读取代码仓库，对应到源码、整理成测试由 agent 完成：

- 控件清单和 `steps.json` 的标记中有 `data-src`（形如 `文件:行`）时，直接打开该行。
- 只有 `data-key`、`resource-id`（Compose 的 testTag）或 `accessible-id` 时，在仓库中搜索该值。
- 按 `steps.json` 整理成项目自己的测试（截图测试场景、Playwright、UI Automator 等），选择器优先使用这些标记，其次是角色加名字，坐标只用于画布。

## 4. 派发任务与操作者

一块屏幕可以配一个操作者：绑定到该屏幕的一条会话，工作目录位于屏幕的数据目录中。派发任务的一方只负责派发和接收结论；查看、点击、输入由操作者完成。

**派发任务的一方**
- 打开屏幕时一并启动操作者：`screen-open {machine, name?, owner?, operator: {alias?}}`。`alias` 是启动别名（未提供时默认使用 Sonnet）；操作者启动失败时，屏幕也不保留，返回 `operator_failed`。`screen-list` 中该屏幕一行的 `operator` 字段即操作者会话。
- 派发一项任务：`screen-task {machine, screen, goal, params?, withinMin?, from?}`，返回 `{task, operator}`，其中 `task` 是回执编号。`goal` 要写清目标以及**如何判定完成**；`params` 是要替换的值；`from` 是接收结论的会话（未提供时为屏幕的所有者会话）。未启动操作者时返回 `no_operator`。
- 结论投递到发起会话的输入队列：一条消息，附 `report.md` 的路径与该任务的目录（`tasks/<编号>/`：`task.json`、`report.md`、`shots/`，以及提交了的 `steps.json`、`sop.md`）。发起会话必须在屏幕所在的机器上，否则无法投递，结论仍保留在该目录中。

**操作者**
- 派发来的消息中包含回执编号、目标、参数与期限；按第 1 节「观察 → 操作」执行。
- 完成后汇报：`screen-task-done {machine, screen, task, verdict, summary, steps?, shots?, stepsJson?, sop?}`。
  - `verdict`：`done` 表示已完成，`summary` 写判断依据（看到了哪个控件、哪段文字），`shots` 附最后一张截图；`failed` 表示无法完成，`summary` 写明在哪一步受阻；`unsure` 表示无法判定，不要勉强下结论。
  - 目标未写明如何判定完成时，不要猜测，返回 `unsure`，在 `summary` 中写出需要询问的问题。
  - `steps` 每步一句；`shots`（最多 20 张）、`stepsJson`、`sop` 填写屏幕所在机器上的**绝对路径**，后端会复制到 `tasks/<编号>/`。同一任务只能汇报一次（重复汇报返回 `task_closed`）。
- 用户接管并交还控制后，该段录制也会投递给操作者（见第 2 节）。
- 屏幕是目标机器上一块独立的虚拟桌面；只在屏幕上操作，不要改动该机器上的其他内容。

## 5. 模拟器与 adb

安卓模拟器是屏幕上运行的一个程序：模拟器与 adb 在目标机器上的绝对路径由用户提供；用户未提供时，向该机器的后端查询：用它的文件命令（`ccm` skill 中的 `files.md`；`files-ls` 列出一层目录，查询的是后端所在的机器）在安卓 SDK 目录中逐级查找 `emulator/emulator` 与 `platform-tools/adb`（`files-find` 只查询文件索引，SDK 目录多半不在索引中），仍找不到时再询问用户，不要猜测。打开屏幕时把 adb 的绝对路径与模拟器的序列号（`emulator-<端口>`）登记到 `screen-open {machine, …, android: {adb, serial}}`，再把模拟器的命令行填入 `screen-launch {machine, screen, argv}`；之后的查看与操作使用 `android-shot`、`android-tap`、`android-type`，后端只使用打开屏幕时登记的那个 adb。
