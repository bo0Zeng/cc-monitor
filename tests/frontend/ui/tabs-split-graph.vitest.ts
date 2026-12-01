/**
 * 〔「一个 store，一个 router」〕**拆 `tabs.ts` 的判据：拆出来的每一份职责单一。**
 *
 * 拆之前 `tabs.ts` 是一个类干五件事（会话状态账 · 路由 · 实时流视图 · tab 栏视图 · 会话动作，
 * 逐件现打写在 `tabs.ts` 的头注里）。拆完是 13 份。「看起来拆开了」有两种假法，本文件各钉一条：
 *
 * ① **搬了家、依赖却没断** —— 比如 tab 栏视图照样 import 会话动作、路由里又直呼 `invoke`。
 *    ⇒ 每一份的**直接运行期依赖**与下面的登记表**两向相等**（多一条、少一条都红）。
 *    登记表每一行都写着「它为什么需要这个」—— 写不出理由的依赖就是职责漏了。
 * ② **组装根又长回去** —— 有人图省事把新逻辑直接写进 `tabs.ts`。
 *    ⇒ `tabs.ts` 的顶层声明 == `{TabManager}`，导出面 == 登记（它对外的 import 面，拆前拆后逐字相同）。
 *
 * 外加三条分工的零命中（**每条带同一谓词的正控**，免得零命中是因为谓词拼错）：
 * - 直呼 `invoke`（`@tauri-apps/api/core`）在 tab 层**零处**（原先只在 `tab-session-actions.ts`，那 11 处收进了包装层）；
 * - 渲染栈（流 / 时间线 / 折叠层 / 卡片 / 逐条渲染）只在 `tab-stream-view.ts`（组装根除外）；
 * - 纯模块（形状 / 落点算术 / store / 路由 / 事实抽取）一处 `document.` / `window.` 都不碰。
 *
 * # 口径（照 `entry-graphs.vitest.ts` 的形状，但量的是源码 import 而不是构建产物）
 *
 * - 「运行期依赖」= 剥注释后的 `import … from` / `export … from`，**`import type` / `export type` 不算**
 *   （TS 编译期擦除，运行期不存在；与 `import-cycle-guard.vitest.ts` 同一口径）。相对路径解析到仓相对文件，
 *   裸包名记成 `npm:<包>`。
 * - 只量**直接**依赖。传递闭包在这里判不了职责：`accounts.ts` 自己就直呼 `invoke`，
 *   tab 栏视图为了画账号徽章要它 —— 那是账号面的事，不是 tab 栏视图长了 IPC。
 *
 * # 买到 / 买不到
 *
 * - ✅ 每一份的依赖面被钉死；分工的三条边界有零命中 ＋ 正控；组装根只剩一个类。
 * - ❌ 行为不变 —— 那由标签页那几份判据（`tabs-*.vitest.ts` 等）买（拆分全程断言一条没改，逐子步全绿）。
 * - ❌ 「职责切得对不对」本身 —— 登记表是人写的切法，本文件只保证代码与切法一致。
 *
 * # 死值验（逐刀：下在哪 · 红在哪；刀后逐字节恢复，恢复后全绿）
 *
 * 读数在交付报告里（本文件不抄数，免得第二份副本漂）。
 */
import { readFileSync, statSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { describe, expect, it } from "vitest";
import { REPO_ROOT } from "../../test-support/repo-root.ts";
import { stripComments } from "../../test-support/strip-comments.ts";
import { nonEmpty } from "../../test-support/non-empty.ts";

const read = (rel: string): string => readFileSync(resolve(REPO_ROOT, rel), "utf8");

/** 一份文件的直接运行期依赖（仓相对路径 / `npm:<包>`），排序去重。 */
export function runtimeImports(rel: string, src: string = read(rel)): string[] {
  const code = stripComments(src, "ts");
  const abs = resolve(REPO_ROOT, rel);
  const out = new Set<string>();
  const re = /(?:^|\n)\s*(?:import|export)\s+([^;]*?)\s*from\s*["']([^"']+)["']/g;
  for (const m of code.matchAll(re)) {
    const clause = m[1].trim();
    if (/^type\b/.test(clause)) continue; // `import type {…}` / `export type {…}`
    const braced = /^\{([\s\S]*)\}$/.exec(clause);
    if (braced) {
      const items = braced[1]
        .split(",")
        .map((s) => s.trim())
        .filter(Boolean);
      if (items.length > 0 && items.every((s) => /^type\s/.test(s))) continue; // `{ type A, type B }`
    }
    const spec = m[2];
    if (!spec.startsWith(".")) {
      out.add(`npm:${spec}`);
      continue;
    }
    const base = resolve(dirname(abs), spec.replace(/\.ts$/, ""));
    let hit: string | null = null;
    // 带扩展名的非 TS 模块（`./x.module.css`）按原样认：它是真的运行期依赖（样式随模块图进窗口）。
    for (const cand of [`${base}.ts`, join(base, "index.ts"), resolve(dirname(abs), spec)]) {
      try {
        if (statSync(cand).isFile()) {
          hit = cand;
          break;
        }
      } catch {
        /* 下一个候选 */
      }
    }
    // 解析不出来的相对 import 不许静默丢掉 —— 丢了就是「少一条边还照样绿」。
    out.add(hit ? relative(REPO_ROOT, hit).replace(/\\/g, "/") : `UNRESOLVED:${spec}`);
  }
  return [...out].sort();
}

/**
 * 拆出来的 13 份 × 它们各自的直接运行期依赖。**这张表就是切法**：每一行的理由写在旁边。
 * 改一份文件的依赖 ⇒ 回来改这里，并写清为什么这一份需要它。
 */
const DEPS: Record<string, readonly string[]> = {
  // 组装根：把下面每一份接起来 ＋ re-export `Tab` 的形状（tab-model）。
  "src/frontend/ui/features/sessions/tabs.ts": [
    "src/frontend/ui/features/sessions/agent-window-open.ts", // 面板那一行 / 派出卡的卡头：开那个子运行自己的窗口
    "src/frontend/ui/app-store.ts", // 会话的号那一份（`appStore.sessionAccount`）换了 ⇒ 重画徽章；e2e 探针的「不一致」照那台写的
    "src/frontend/ui/features/sessions/record/cards/subagent.ts", // 运行表到了：派出子运行的那张卡标上是哪个、什么状态
    "src/frontend/ui/control-said.ts", // ↗ 结局浮层里的机器名（`machineName`）
    "src/frontend/ui/features/sessions/end-confirm.ts", // 隐藏 · 取消隐藏：照本机后端合好的回包出那一条（`sayReply`，经 `tab-hide` 的宿主）
    "src/frontend/ui/copy-table.ts", // W 关掉之后那条「已关闭 · 撤销」
    "src/frontend/ui/kit/detail.ts", // ↗ 浮层更新没成：［复制详情］复制壳带回的那份详情（`detailOf`）
    "src/frontend/ui/kit/toast.ts", // bringActiveTerminalToFront：非 Windows 说一句实话
    "src/frontend/ui/features/sessions/launch/new-session.ts", // forkFrom：消息流「从这里分叉」开起新会话框（分叉随起会话那一个请求写）
    "src/frontend/ui/open-settings.ts", // 栏底机器条那一行的修法（重新连接以外）开那台的机器页
    "src/frontend/ui/settings-dest.ts", // 同上：那台机器页那个目的地
    "src/frontend/ui/features/sessions/launch/launch-slot.ts", // 起新会话之后的占位标签页：栏末那几行与盖在消息流上的那一页（报到了换成真的）
    "src/frontend/ui/front-result.ts", // 拉窗结局 ⇒ 底部一条的标题 · 正文 · 按钮
    "src/frontend/ui/features/machines/public.ts", // machines 的公开面（`updateBackendOf`）：↗ 浮层［更新］就地把这一版换到那台（与机器卡同一处部署）
    "src/frontend/ui/ipc/one-in-flight.ts", // 任务清单那一问（建 tab · `refreshTasks`）同一会话一次一问、回来至多补一趟
    "src/frontend/ui/ipc/origin.ts", // 本机 / 远端只经这一处判（线上缺省 = 本机的那一下表示法转换也在这里）
    "src/frontend/ui/features/sessions/record/live-card.ts", // 中转抄出的流式活卡：tap 格进状态机、同对账键的记录落盘即撤卡；子运行那几行
    "src/frontend/ui/features/sessions/record/record-reads.ts", // 出口省掉的正文展开那一下按骨架偏移取回那一行（`readRecordById`，挂在 tab 的 `fullRecord` 上）
    "src/frontend/ui/features/sessions/record/runs.ts", // 监控板 peek 的子运行名：标签缺席时的通用叫法只住 `runs.ts::runLabel`
    "src/frontend/ui/features/sessions/tab-bar-drag.ts",
    "src/frontend/ui/features/sessions/tab-bar-prefs.ts",
    "src/frontend/ui/features/sessions/tab-bar-view.ts",
    "src/frontend/ui/features/sessions/launch/tab-batch-menu.ts", // 多选之后右键：批量菜单
    "src/frontend/ui/features/sessions/launch/tab-batch-run.ts", // 隐藏那几件交本机后端那一批（`askSessions`，经 `tab-hide` 的宿主）
    "src/frontend/ui/features/sessions/tab-menu.ts",
    "src/frontend/ui/features/sessions/tab-router.ts",
    "src/frontend/ui/features/sessions/tab-selection.ts", // 多选的选中集合 ＋ 锚点
    "src/frontend/ui/features/sessions/tab-session-actions.ts",
    "src/frontend/ui/features/sessions/tab-session-facts.ts",
    "src/frontend/ui/features/sessions/tab-hide.ts", // 进 · 出隐藏组那几件（帧上那一格落到 tab 上 · 隐藏 / 取消隐藏 · 撤销）
    "src/frontend/ui/features/sessions/session-hidden.ts", // 新建的 tab 血缘那一格的空值（`NO_LINEAGE`）
    "src/frontend/ui/features/sessions/session-hidden-cmds.ts", // 「无人答时自动答」那一格（`history-annotate`）
    "src/frontend/ui/features/sessions/session-face.ts", // 会话事实投影里在等什么（`needsOf`）
    "src/frontend/ui/features/sessions/face-can.ts", // 那台的脸上能做什么（关 / 拉前 · 说不清那一张）
    "src/frontend/ui/features/sessions/tab-store.ts",
    "src/frontend/ui/features/sessions/tab-stream-view.ts",
    "src/frontend/ui/features/sessions/record/tasks-panel.ts", // ensureTab：初始 task 快照
    "src/frontend/ui/features/sessions/views/facts-source.ts", // ensureTab：每个 tab 一份会话事实的数据源（问后端 `history-facts`）
  ],
  // ① 形状：只有类型。
  "src/frontend/ui/features/sessions/tab-model.ts": [],
  // ③ 冷读排班：只排「什么时候问」，问与落都是 `FactsSource` / `TurnFold` 的（只有类型依赖）。
  "src/frontend/ui/features/sessions/tab-cold-reads.ts": [],
  // ④ 落点算术：纯函数，只认集合表的增删。
  // 默认组名「组 N」进了文案表 ⇒ 取文口。
  // 组员是 `Tab.group` ⇒ 不再改组表，只回「怎么动」。
  "src/frontend/ui/features/sessions/tab-drop.ts": [],
  // ① store：只存东西、只做顺序运算、只有一份订阅。摘要只拿来比变没变（不按活 / 死数），不要 `face-can`。
  // 「只有一份订阅」建在唯一的 pub-sub 原语上（`app-store.ts::Slice`）。
  // 摘要也比每个 tab 的点 · 在等什么（运行中 → 空闲数量不变，会话头也得重画）⇒ 要 `session-face` 的 `dotOf` · `needsOf`。
  // 栏上的先后不在这里（照组的账那一份 `bar`，`tab-bar-prefs.ts::rows`）。
  "src/frontend/ui/features/sessions/tab-store.ts": ["src/frontend/ui/app-store.ts", "src/frontend/ui/features/sessions/session-face.ts"],
  // ② 路由：只写「上次的 tab」那一格 localStorage。没有终端可去的不自动跟随 ⇒ `hasTerminal`。
  "src/frontend/ui/features/sessions/tab-router.ts": ["src/frontend/ui/local-storage.ts", "src/frontend/ui/features/sessions/face-can.ts"],
  // ① 会话事实的投影（后端出成品 ⇒ tab 上的 Map / Set / 两格）：只有类型依赖。
  //   原先的两条（agent 工具名判定 `cards/subagent.ts` · 写类工具表 `panorama/session-files.ts`）随抽取器一起搬进了后端。
  // 血缘那两格（`startedBy` · `children`）的解码与比较住 `session-hidden.ts`（纯函数，零 IPC）。
  "src/frontend/ui/features/sessions/tab-session-facts.ts": ["src/frontend/ui/features/sessions/session-hidden.ts"],
  // ② 进 · 出隐藏组那几件：帧上那一格落到 tab 上、撤销期里放回原位；命令与 toast 经宿主（交本机后端一批、照回包说）。
  //   一格比一格 · 进出隐藏组那一问（`sameHidden` · `hiddenMove`）· 问不到时那一条的字（文案表）。
  "src/frontend/ui/features/sessions/tab-hide.ts": ["src/frontend/ui/copy-table.ts", "src/frontend/ui/features/sessions/session-hidden.ts"],
  // ③ 实时流视图：渲染栈 ＋ 骨架 ＋ 大纲 ＋ 分叉按钮，骨架索引与正文都经通道问那台后端。
  // 大纲的界面从直接建 `UserInputPanel` 换成建查找面板（它里面挂着大纲）⇒ `user-input-panel` 只剩类型依赖。
  "src/frontend/ui/features/sessions/tab-stream-view.ts": [
    "src/frontend/ui/agent-profile.ts", // 渲染上下文 / 刻度悬停：说话那一方叫什么（按会话的那一家取短名）
    "src/frontend/ui/features/sessions/record/body-cache.ts", // 卡正文缓存：交回占位 / 尾部窗口的卡滚回来、预取回来的正文从这里拿
    "src/frontend/ui/features/sessions/record/branch-button.ts",
    "src/frontend/ui/features/sessions/record/branch-fold.ts",
    "src/frontend/ui/features/sessions/record/cards/index.ts",
    "src/frontend/ui/copy-table.ts", // 上翻哨兵 · 查找失败那几句进了文案表
    "src/frontend/ui/features/sessions/record/height-estimate.ts",
    "src/frontend/ui/features/sessions/record/height-refiner.ts", // 第二级估高：视口附近的占位行交 Worker 精算
    "src/frontend/ui/ipc/chan-caller.ts", // 丢格之后往后补那一件的期限：开头 `budgetWithin` 造一次（造期限的那一手）
    "src/comms/inward/chan.ts", // 同上：每问交 `remaining(budget)`（那一件还剩多少，不重新计时）
    // `ipc/commands.ts` 出列：按偏移 / 按行号取正文那两条包装退役，改经 `record-reads.ts` 走通道。
    "src/frontend/ui/features/sessions/record/live-window.ts", // 建 tab 的渲染那一半（`mountTabDom`）与从头重读时新建 `TailWindow` / `SeqSet`
    "src/frontend/ui/features/sessions/tab-cold-reads.ts", // 每个 tab 的第一趟会话事实 ＋ 轮次什么时候问（当前的先、后台空闲时一个一个）
    // 会话事实到了之后在消息流里补画的那几样（`factsLanded`，原在组装根）：
    "src/frontend/ui/features/sessions/record/cards/step-line.ts", // 会话事实说在等批准的那一步：那一行照画 / 不等了回到在跑
    "src/frontend/ui/features/sessions/record/cards/api-error.ts", // applyRetries：每串重试的结局 ⇒ 消息流里的重试细条照画
    "src/frontend/ui/features/sessions/record/cards/speaker-bar.ts", // applyNotices：照会话事实的通知组摆收场通知
    "src/frontend/ui/features/sessions/record/record-reads.ts", // 按偏移 / 按行号取正文经通道问那台后端（`history-page` · `history-lines`，后端出记录行）
    "src/frontend/ui/features/sessions/record/record-timeline.ts",
    "src/frontend/ui/features/sessions/record/render-stream-record.ts",
    "src/frontend/ui/features/sessions/record/render.ts", // 关 tab 时 `releaseEnhanceRoot`：lazy 补算的 IO 按滚动容器分
    "src/frontend/ui/features/sessions/session-reads.ts", // 会话读面三问改走通道：骨架索引 ＋ 会话内查找经它问那台后端（替掉包装层那两条）
    "src/frontend/ui/features/sessions/session-face.ts", // 流里在等的那几处（刻度 · 那一步 · 建卡上下文）照 `needsOf`：脸说在等 ＋ 事实里那一份
    "src/frontend/ui/features/sessions/record/skeleton-view.ts",
    "src/frontend/ui/features/sessions/startup-perf.ts", // 冷起首个标签页的正文走按行号补读：首批那一句与启动 timeline 在这条路上记
    "src/frontend/ui/features/sessions/record/stream.ts",
    // `face-can.ts` 出列：只给后台物化队列认「已结束的不进队」，那一路删了（A17-45-3-4）。
    "src/frontend/ui/features/sessions/record/turn-rail.ts", // 轮次刻度：每个 tab 一份（同一份轮），挂在流外、随 tab 同进同出
    "src/frontend/ui/features/sessions/record/turn-fold.ts", // 按轮折叠：每个 tab 一份（问后端 `history-turns`），开关「过程默认展开」
    "src/frontend/ui/keybindings/registry.ts", // 会话头「⋯」里那个开关右侧灰字：`Ctrl+O` 此刻绑的键
    "src/frontend/ui/features/sessions/record/views/outline-source.ts",
    "src/frontend/ui/features/sessions/history/views/session-find.ts", // 查找面板（搜索 ／ 大纲两个模式）
    "src/frontend/ui/features/sessions/record/views/session-viewer.ts", // 只为 revealCard（方向别扭的那条，理由在 import 处）
  ],
  // ④ tab 栏视图：画按钮（账号徽章 · 状态灯 · 分组 · ↗ 的 OS 门），手势全交宿主。
  "src/frontend/ui/features/sessions/tab-bar-view.ts": [
    "src/frontend/ui/account-color.ts", // 号徽章与号色（读公共 store 那一格）
    "src/frontend/ui/features/sessions/tab-rename.ts", // 标签页就地改名：双击标题 · 登记给菜单 / 命令面板用的那一口
    "src/frontend/ui/machine-strip.ts", // 栏底机器条：一行一台没连上的（照那台的状态成品摆）
    "src/frontend/ui/app-store.ts", // 号徽章 · 悬停那两行照会话那台写好的 `session-account`；停发那一句照 `rotation-view`：都从 store 读
    "src/frontend/ui/copy-table.ts", // 按钮上的图标 · 悬停提示 · 集合名提示进了文案表
    "src/frontend/ui/keybindings/registry.ts", // 组头就地改名：改名时 Esc 走 overlay 栈；悬停提示里现拼键位
    "src/frontend/ui/kit/badge.ts", // 机器徽标 · 「需手动」计数 · 键帽
    "src/frontend/ui/kit/icon.ts", // 行尾动作 · 刷新 · 图钉 · 齿轮（Phosphor）
    "src/frontend/ui/kit/fold.ts", // 组头 ⌄（同一颗折叠号：开合转 90°）
    "src/frontend/ui/kit/menu.ts", // 组的菜单（「⋯」/ 组头右键）
    "src/frontend/ui/kit/morph.ts", // 行与组头照新的一串摆（`place`：留着的原地不动、次序不对才挪）
    "src/frontend/ui/kit/popover.ts", // 「需手动」点开的那个浮层（开 · 关 · 数据变了原地换内容）
    "src/frontend/ui/features/sessions/asks/needs-panel.ts", // 那个浮层里排什么（会话 · 计划项 · 会话外的每一项 · 断开 / 无法读取）
    "src/frontend/ui/features/sessions/asks/needs-book.ts", // 两颗各读核心合好的一列：哪一列对哪颗点、叫什么只在 `columnFace` 一处（P29 块三）
    "src/frontend/ui/open-settings.ts", // 浮层里写了认不出的家的号那一行［去设置］：开设置窗
    "src/frontend/ui/settings-dest.ts", // 那一行落到设置窗账号栏那个号（`accountOf`：带家的锚点）
    "src/frontend/ui/kit/status-dot.ts", // 状态点
    "src/frontend/ui/kit/tooltip.ts", // 悬停卡（锚在行右侧）· 行尾动作的悬停提示
    "src/frontend/ui/features/sessions/session-face.ts", // 一个会话读成什么：状态点 · 状态句 · peek · 需手动（标签页行 · 会话头 · 悬停卡同一份）
    "src/frontend/ui/features/sessions/tab-drop.ts", // 照 `bar` 摆好的行：组头的子树到哪 · 哪一组是隐藏组
    "src/frontend/ui/features/sessions/tab-group-rename.module.css", // 组头就地改名那个输入框的样式（UC2：新样式一律 module）
    "src/frontend/ui/features/sessions/session-status.ts",
    "src/frontend/ui/features/sessions/face-can.ts", // 按钮上的两个状态类 · ↗ / 中键的两道门（↗ 灰不灰 · 那一句：`frontWhy`）
    "src/frontend/ui/features/sessions/tab-hold.module.css", // 停发标那一格的样式
  ],
  // ④ 拖拽：落点算成意图（`tab-drop.ts`），松手经分组那一份交组的账（后端算落下后的先后与组）。
  // 「松开 → 独立窗口」进了文案表 ⇒ 取文口。
  "src/frontend/ui/features/sessions/tab-bar-drag.ts": [
    "src/frontend/ui/copy-table.ts",
    "src/frontend/ui/keybindings/registry.ts", // 拖拽中 Esc ＝ 取消：走弹层栈
    "src/frontend/ui/kit/status-dot.ts", // 影子：状态点 ＋ 标题（同行上的写法）
    "src/frontend/ui/features/sessions/session-face.ts", // 影子那一行读成什么（`dotOf` · 点的名字 `stateWord`；标题照抄 `Tab.title`）
    "src/frontend/ui/features/sessions/tab-drop.ts",
    "src/frontend/ui/features/sessions/tab-group.module.css", // 插入线 · 引导线点亮 · 小标签 · 出栏影子
  ],
  // ④ 分组 · 固定 · 先后：照组的账（`group-book.ts`，只有类型依赖）那一份 `bar` 画、改的动作交给它；这扇窗的看法（收着的组）落 `config.json`。
  // 固定复活的空态文字住文案表（说到会话状态的字一处定）。
  "src/frontend/ui/features/sessions/tab-bar-prefs.ts": [
    "src/frontend/ui/copy-table.ts",
    "src/frontend/ui/kit/toast.ts", // 分组 / 固定 / 拖动没交成出声（INVARIANTS §12）
    "src/frontend/ui/features/sessions/tab-bar-state.ts",
    "src/frontend/ui/features/sessions/tab-drop.ts", // 照 `bar` 摆成栏上的行（`layRows`）· 哪一组是隐藏组（`isHiddenKind`）
    "src/frontend/ui/features/sessions/face-can.ts", // `bar` 里还没有的那一条画不画：已结束的不画（`isEnded`）
  ],
  // ⑤ 菜单放哪几项：账号 flyout · tmux 判据 · attach / 预览 · 菜单控件 · 会话动作。
  "src/frontend/ui/features/sessions/tab-menu.ts": [
    "src/frontend/ui/features/sessions/tab-rename.ts", // 「改标题」：栏上就地改 · 没有栏走对话框
    "src/frontend/ui/agent-profile.ts", // 恢复 ▸ 的账号组：这一家有没有账号这一维 · 叫什么（会话是哪一家由会话事实给）
    "src/frontend/ui/control-said.ts", // 那台握手时说过做不到的几项置灰：`unavailableSaid`（事实住 monitor 那份 Offer）
    "src/frontend/ui/copy-table.ts", // 固定那一项的两句提示（说到会话状态）住文案表
    "src/frontend/ui/ipc/origin.ts", // 本机 / 远端各给哪几项（原先是 backend-policy 的 LOCAL ＋ 各处 `=== null`）
    "src/frontend/ui/features/sessions/launch/resume-menu.ts",
    "src/frontend/ui/features/sessions/launch/session-open.ts", // 在终端里打开 · 就地恢复 · 恢复 ▸ 交那台（`session-open`） // 「恢复 ▸」那一组选项怎么摆（历史页「恢复 ▾」同一个组件）
    "src/frontend/ui/features/sessions/launch/new-session.ts", // 「恢复 ▸」最底下「在此目录新建会话」：开起新会话框（历史页同一个）
    "src/frontend/ui/kit/menu.ts",
    "src/frontend/ui/features/sessions/face-can.ts", // 给 Resume 还是给换号重启 · 本机「杀死会话」占位
    "src/frontend/ui/features/sessions/sessions-where.ts", // 在终端里打开命中几个 · 恢复 ▸ 的勾：问那台（`sessions-where`）
    "src/frontend/ui/keybindings/registry.ts", // 菜单项右侧现拼当前键位（在新窗口打开 N · 打开工作目录 E …）
  ],
  // ⑤ 会话动作。原先是「tab 层唯一直呼 invoke 的一份」；那 11 处收进了包装层，
  //   本份从此与其余几份一样只经 `ipc/commands.ts` 说话。
  "src/frontend/ui/features/sessions/tab-session-actions.ts": [
    "src/frontend/ui/kit/dialog.ts", // 杀会话的确认（原 `window.confirm`：真 app 里恒真值，等于没问）
    "src/frontend/ui/copy-table.ts", // 杀空 tmux / 杀会话的确认与回执（说到会话状态）住文案表
    "src/frontend/ui/kit/toast.ts",
    "src/frontend/ui/feature-ports.ts", // files 交的口（`filesPort().openFileWindow`）：远端会话「打开工作目录」（老 SFTP 面板删了，改开文件窗口）
    "src/frontend/ui/ipc/commands.ts",
    "src/frontend/ui/ipc/origin.ts", // 本机 / 远端各走哪条动作
    "src/frontend/ui/resync.ts", // 关卡 2 拒了结束会话 ⇒ 提示带「对齐后重试」（认拒绝码 ＋ 对齐 ＋ 再做一次，都在那一个口）
    "src/frontend/ui/features/sessions/launch/session-open.ts", // 恢复交那台（`session-open`：判号 · 放在哪 · 问记录都在那台，记录在不在随整份脸回来）
    "src/frontend/ui/features/sessions/session-reads.ts", // 那台重新对齐过 ⇒ 固定条逐条问记录还在不在（经通道问 `history-record`）
    "src/frontend/ui/features/sessions/launch/tab-batch-run.ts", // 杀交那台（`sessions-stop`，与批量同一条）
    "src/frontend/ui/features/sessions/end-confirm.ts", // 结束会话那一个确认框与那一种结局（右键 · 多选 · 终端名单 · 占位同一份）
    "src/frontend/ui/kit/detail.ts", // ［重新连接］被拒 ⇒ 那一句与复制详情（`saidOf` · `detailOf`）进状态栏消息
  ],
};

const SPLIT = Object.keys(DEPS).filter((f) => f !== "src/frontend/ui/features/sessions/tabs.ts");

/** 渲染栈（逐条渲染 · 卡片 · 流 · 时间线 · 折叠层）。 */
const RENDER_STACK = [
  "src/frontend/ui/features/sessions/record/render-stream-record.ts",
  "src/frontend/ui/features/sessions/record/cards/index.ts",
  "src/frontend/ui/features/sessions/record/stream.ts",
  "src/frontend/ui/features/sessions/record/record-timeline.ts",
  "src/frontend/ui/features/sessions/record/branch-fold.ts",
];
const INVOKE = "npm:@tauri-apps/api/core";
/** 纯模块：零 DOM 全局。 */
const PURE = [
  "src/frontend/ui/features/sessions/tab-model.ts",
  "src/frontend/ui/features/sessions/tab-drop.ts",
  "src/frontend/ui/features/sessions/tab-store.ts",
  "src/frontend/ui/features/sessions/tab-router.ts",
  "src/frontend/ui/features/sessions/tab-session-facts.ts",
];

describe("〔U2〕拆 tabs.ts：每一份的直接运行期依赖 == 登记（两向）", () => {
  it("★ 抽取器自检：一份已知有 import 的文件抽得出来，一份 type-only 的抽成空（否则下面整张表在空转）", () => {
    expect(runtimeImports("src/frontend/ui/features/sessions/tab-stream-view.ts")).toContain("src/frontend/ui/features/sessions/record/render-stream-record.ts");
    expect(runtimeImports("src/frontend/ui/features/sessions/tab-model.ts")).toEqual([]);
    // type-only 两种写法都要排掉；值 import 与 re-export 都要算。
    const probe = [
      'import type { A } from "./tab-store";',
      'import { type B } from "./tab-drop";',
      'import { C, type D } from "./tab-router";',
      'export { E } from "./tab-menu";',
      'export type { F } from "./tab-bar-view";',
      '// import { G } from "./tab-bar-drag";',
    ].join("\n");
    expect(runtimeImports("src/frontend/ui/features/sessions/tabs.ts", probe)).toEqual(["src/frontend/ui/features/sessions/tab-menu.ts", "src/frontend/ui/features/sessions/tab-router.ts"]);
  });

  it("★ 登记的份数 == 盘上 src/tab-*.ts ＋ tabs.ts 里「U2 拆出来的」那几份（拆出去的每一份都得进表）", () => {
    // `tab-bar-state.ts` 是拆之前就在的那一份（盘上那一层），不在这张表里。
    const src = read("src/frontend/ui/features/sessions/tabs.ts");
    const header = src.slice(0, src.indexOf("*/")); // 只认文件头那一块注释（拆分地图）
    const named = new Set([...header.matchAll(/`(tab-[a-z-]+\.ts)`/g)].map((m) => SPLIT.find((f) => f.endsWith(`/${m[1]}`)) ?? `src/frontend/ui/${m[1]}`));
    expect([...named].sort(), "tabs.ts 头注拆分地图里点名的份 == 登记表里拆出来的份").toEqual(
      [...SPLIT].sort(),
    );
  });

  for (const [file, want] of Object.entries(DEPS)) {
    it(`${file}`, () => {
      expect(runtimeImports(file), `${file} 的直接运行期依赖变了 —— 回登记表写清为什么这一份需要它`).toEqual(
        [...want].sort(),
      );
    });
  }
});

describe("〔U2〕分工的三条边界（零命中 ＋ 同一谓词的正控）", () => {
  // 原题「直呼 invoke 只在 tab-session-actions.ts」：那一份的 11 处收进了包装层
  //   （`src/frontend/ui/ipc/commands.ts`），tab 层从此**零处**直呼。正控改到包装层自己身上（同一个谓词）。
  it("★ 直呼 invoke 在 tab 层零处（正控：包装层自己命中）", () => {
    const hits = SPLIT.filter((f) => runtimeImports(f).includes(INVOKE));
    expect(runtimeImports("src/frontend/ui/ipc/commands.ts"), "正控：包装层必须命中（否则谓词拼错了）").toContain(INVOKE);
    expect(hits).toEqual([]);
    expect(runtimeImports("src/frontend/ui/features/sessions/tabs.ts"), "组装根也不许直呼").not.toContain(INVOKE);
  });

  it("★ 渲染栈只在 tab-stream-view.ts（组装根除外）", () => {
    const hits = SPLIT.filter((f) => runtimeImports(f).some((d) => RENDER_STACK.includes(d)));
    expect(hits).toEqual(["src/frontend/ui/features/sessions/tab-stream-view.ts"]);
    // 正控：流视图五样全都命中。
    expect(RENDER_STACK.every((d) => runtimeImports("src/frontend/ui/features/sessions/tab-stream-view.ts").includes(d))).toBe(true);
  });

  it("★ 纯模块一处 document. / window. 都不碰", () => {
    const dom = (rel: string): number =>
      (stripComments(read(rel), "ts").match(/\b(?:document|window)\./g) ?? []).length;
    expect(dom("src/frontend/ui/features/sessions/tab-bar-view.ts"), "正控：tab 栏视图必然碰 DOM（否则谓词拼错了）").toBeGreaterThan(0);
    expect(Object.fromEntries(PURE.map((f) => [f, dom(f)]))).toEqual(
      Object.fromEntries(PURE.map((f) => [f, 0])),
    );
  });
});

describe("〔U2〕tabs.ts 只剩组装根", () => {
  const code = stripComments(read("src/frontend/ui/features/sessions/tabs.ts"), "ts");

  it("★ 顶层声明 == { TabManager }", () => {
    const decls = [
      ...code.matchAll(
        /^(?:export\s+)?(?:default\s+)?(?:abstract\s+)?(?:class|function|const|let|var|interface|type|enum)\s+([A-Za-z_$][\w$]*)/gm,
      ),
    ].map((m) => m[1]);
    expect(decls).toEqual(["TabManager"]);
  });

  // U2 拆完时 `TabManager` 上给旧判据留了二十来个同名 `protected` 转交（值住新家），
  // 只为标签页判据按旧私有名直读。判据已改成直指新家（`tabs-rig.ts` 的 `TMHomes`）⇒ 转交删光。
  // 本格钉「不再长回来」：`protected` 在这个类里**只**有过这一种用途。
  it("★ 〔S4〕TabManager 上零 `protected` 成员（给旧判据的转交不再长回来；同一谓词的正控）", () => {
    const protectedMember = /^[ \t]+protected\s+(?:get\s+|set\s+|readonly\s+)?[A-Za-z_$][\w$]*/gm;
    expect(
      "  protected get tabs(): Map<string, Tab> {\n    protected barEl: HTMLElement,\n".match(protectedMember),
      "正控：旧转交的两种写法（访问器 · 参数属性）必须各命中一处（否则谓词拼错了）",
    ).toEqual(["  protected get tabs", "    protected barEl"]);
    expect(code.match(protectedMember) ?? []).toEqual([]);
  });

  it("★ 导出面 == 拆之前的 import 面（逐名两向相等）", () => {
    const names = new Set<string>();
    for (const m of code.matchAll(/^export\s+(?:type\s+)?\{([^}]*)\}/gm)) {
      for (const n of m[1].split(",").map((s) => s.trim().replace(/^type\s+/, "")).filter(Boolean)) {
        names.add(n);
      }
    }
    for (const m of code.matchAll(/^export\s+class\s+([A-Za-z_$][\w$]*)/gm)) names.add(m[1]);
    expect([...names].sort()).toEqual(
      [
        "TabManager",
        // tab-model.ts
        "Tab",
        "TabsSummary",
        // tab-drop.ts 那几个落点算术不再经这里转：分组重做换了整套落点，判据直接从 `tab-drop.ts` 取。
      ].sort(),
    );
  });
});

/**
 * 〔8a ④ 一个口子〕**一个 tab 的渲染那一半只经流视图**（`TabStreamView`，`TabStreamDom` 那几格）：组装根与拆出来的别的每一份
 * 不直接读写渲染管线（流 · 时间线 · 折叠层 · 去重集合 · 尾部窗口账本 · 骨架 · 批期缓冲 · 大纲 · 按轮折叠 · 刻度 · 工具卡挂点），
 * 会话事实什么时候问也只在流视图（冷读排班 `tab-cold-reads.ts`：当前的先、后台的排着）。
 * 口径：剥注释后的 `.<格名>` 成员访问（`window.` 全局前面没有点，不算）；`facts.refresh(` 直呼。同一谓词在流视图上的正控。
 */
describe("〔8a ④〕渲染那一半只经流视图（零命中 ＋ 正控）", () => {
  const RENDER_HALF = [
    "seenSeqs",
    "window",
    "skeleton",
    "skeletonFetch",
    "stream",
    "streamEl",
    "timeline",
    "branchFolder",
    "turnFold",
    "turnRail",
    "midBatchBuffer",
    "fillHandler",
    "outline",
    "inputsEl",
    "inputsPanel",
    "toolUseElements",
    "pendingToolResults",
  ];
  const member = new RegExp(String.raw`\.(?:${RENDER_HALF.join("|")})\b`, "g");
  const factsAsk = /\bfacts\.refresh\(/g;
  const VIEW = "src/frontend/ui/features/sessions/tab-stream-view.ts";
  const COLD = "src/frontend/ui/features/sessions/tab-cold-reads.ts";
  /** 组装根 ＋ 拆出来的每一份，去掉流视图自己、冷读排班（流视图的一部分）与只有类型的形状。 */
  const OUTSIDE = ["src/frontend/ui/features/sessions/tabs.ts", ...SPLIT].filter((f) => f !== VIEW && f !== COLD && f !== "src/frontend/ui/features/sessions/tab-model.ts");
  const hits = (rel: string, re: RegExp): string[] => stripComments(read(rel), "ts").match(re) ?? [];

  it("★ 组装根与别的 tab-* 零处碰渲染那一半（正控：流视图同一谓词命中）", () => {
    nonEmpty(hits(VIEW, member));
    expect(Object.fromEntries(OUTSIDE.map((f) => [f, hits(f, member)]))).toEqual(Object.fromEntries(OUTSIDE.map((f) => [f, []])));
  });

  it("★ 会话事实什么时候问只在流视图（正控：冷读排班同一谓词命中）", () => {
    nonEmpty(hits(COLD, factsAsk));
    expect(Object.fromEntries(OUTSIDE.map((f) => [f, hits(f, factsAsk)]))).toEqual(Object.fromEntries(OUTSIDE.map((f) => [f, []])));
  });

  it("★ 组装根不再引渲染那一半的零件（尾部窗口账本 · 卡片补画那几样）", () => {
    const deps = runtimeImports("src/frontend/ui/features/sessions/tabs.ts");
    for (const d of ["live-window", "cards/step-line", "cards/api-error", "cards/speaker-bar"]) {
      expect(deps, d).not.toContain(`src/frontend/ui/${d}.ts`);
    }
  });
});
