/**
 * **主窗口**的 bootstrap（入口模块是 `entry-main.ts`，由 `index.html` 加载）。
 * 设置窗 · 独立 viewer 窗 · 单独终端窗各有自己的入口，不加载本文件。
 * 这里只是壳：主区（标签页栏 · 消息流 · 会话头 · 输入框 · 底部抽屉）归登记处里登 `body` 的那个功能，别的功能各自 `mount`（`features/mounts.ts`）。
 * DOMContentLoaded 后按序：
 * 1. `loadTheme()` 从 config.json 应用 CSS 变量
 * 2. 状态栏骨架 · overlay 路由；等主区那个功能建好（`body`），再交各功能 mount
 * 3. 命令面板 · 窗口那几键；装全局快捷键 dispatcher（keybindings/）+ 外链 click 代理（openUrl）
 * 4. `bindEvents()` 订阅通道那几条流：会话行（含起停那几格）· 活卡 · 各功能登的主题
 * 5. `emit("frontend-ready")` 通知后端 replay 历史
 *
 * 另持有启动 perf 测量（`window.__ccmPerf`，与后端 lib.rs 的 t0 互补看完整启动管线）。
 * HMR 走 full reload（不引框架，原生 DOM，强制整页重载简化心智模型）。
 */
import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { icon } from "./kit/icon";
import { HEAD_IDS, type HeadId } from "./global-dests";
import { LS_KEYS, safeGet, safeSet } from "./local-storage";
import { bindEvents } from "./events";
import { mountTabBarResizer } from "./tab-bar-width";
import { loadTheme } from "./theme";
import { SETTINGS_APPLIED_EVENT } from "./settings";
import { CommandBarView, type Command } from "./views/command-bar";
import { undoLatest } from "./kit/toast";
import { KeysOverview } from "./views/keys-overview";
import { StatusMessages } from "./status-messages";
import { restoreZoom, stepZoom } from "./zoom";
import { mountTabBarFold, tabBarManuallyFolded, toggleTabBarFold } from "./tab-bar-fold";
import { bindErrorToast } from "./backend-errors";
import { createUnknownKeysBar } from "./settings/unknown-keys-notice";
import { openSettingsWindow } from "./open-settings"; // 点「设置」有反馈（不 import 设置面板）
import * as dest from "./settings-dest";
import { onMachineState, readMachineNames } from "./machine-feed";
import type { Machine } from "./ipc/origin";
import { dispatcher, KeybindingDispatcher } from "./keybindings/registry";
import { getKeybindings, readKeybindings } from "./keybindings/store";
import { installGlobalClickDelegation } from "./entry-render-common";
import type { Changed, Topic } from "./changed-stream";
import type { FrontendReadyPayload } from "./generated/FrontendReadyPayload";
import { FRONTEND_READY, SESSION_LINES_KIND } from "./generated/shell-names";
import { copyText } from "./copy-table";
import { OverlayRouter } from "./overlay-router";
import { MOUNTS } from "./features/mounts";
import { PORTS } from "./features/ports";
import { installPorts } from "./feature-ports";
import { pickOn, watchFeatures, type CommandCell, type SessionsSurface, type ShellHost } from "./ui-feature";

// === 启动 perf 测量 ===
// performance.now() 自页面 navigation start 起；前端各阶段时间点。
// 跟后端 lib.rs 的 t0 (进程启动 Instant) 互补 —— 前后端协同看完整管线。
declare global {
  interface Window {
    __ccmPerf: {
      domContentLoaded: number;
      themeLoaded?: number;
      frontendReadyEmit?: number;
      firstJsonlBatch?: number;
      firstPayloadDrained?: number;
      batchDrainEnd?: number;
      onBatchEndFired?: number;
      /** content 记录真实建卡数（renderMessage 走到的次数） */
      recordsRendered?: number;
      /** 被尾部优先门控收纳（不建卡）的 content 记录数 */
      recordsDeferred?: number;
    };
  }
}
window.__ccmPerf = {
  domContentLoaded: 0,
};

// Vite HMR 默认在没显式 `hot.accept` 时对 TS 文件部分热替换，可能让旧模块的
// 已注册 listener / 已渲染 DOM 与新代码并存。对监控这种长跑+事件密集的应用，
// 部分热替换会造成视觉错乱、消息重复 listener、event_replay 状态不一致。
// 强制：任何 hot update 一律 full reload，保证 monitor 视图永远是单一一致版本。
if (import.meta.hot) {
  import.meta.hot.accept(() => {
    window.location.reload();
  });
}

// 全局错误捕获（渲染到 status-bar）在 `entry-common.ts`，四个入口共用。

// 功能之间的口（sessions ↔ accounts）：本窗起步先装上，用的那几处经 `feature-ports.ts` 取。
installPorts(PORTS);

window.addEventListener("DOMContentLoaded", async () => {
  window.__ccmPerf.domContentLoaded = performance.now();
  mountTabBarFold(); // 栏收不收（窗宽 / 手动）先定，免得窄窗启动先闪一下宽栏
  restoreZoom();
  console.info(
    `[perf] DOMContentLoaded @ ${window.__ccmPerf.domContentLoaded.toFixed(0)}ms (since navigation start)`,
  );
  // 主题尽早应用，避免渲染抖动
  await loadTheme();
  window.__ccmPerf.themeLoaded = performance.now();

  // 只读窗口与设置窗口不经过这里：各有自己的 html 与入口（`viewer.html → entry-viewer.ts`、`settings.html → entry-settings.ts`）。

  const tabBar = document.getElementById("tab-bar");
  const streamRoot = document.getElementById("message-stream");
  const status = document.getElementById("status-bar");

  if (!tabBar || !streamRoot || !status) {
    console.error("layout containers missing");
    return;
  }

  // 状态栏：消息 · 待办 · 空 · 这个会话的几枚（任务 · agent · 上下文 · 账号）· 竖线 · 命令。没内容的那枚不渲染。
  //   功能登的几枚落在三处：`lead`（空白之前）· `chip`（竖线前那一组）· 竖线本身（账号那一枚在它前后挪）。
  status.innerHTML = "";
  // 最左「消息」：本次运行里最近 20 条提示（toast 收进来的那几条也在这里找得回）。
  status.appendChild(new StatusMessages().el);
  const statusSpacer = document.createElement("span");
  statusSpacer.className = "status-sp";
  status.appendChild(statusSpacer);
  const statusDivider = document.createElement("span");
  statusDivider.className = "status-divider";
  statusDivider.setAttribute("aria-hidden", "true");
  status.appendChild(statusDivider);
  // 底部抽屉里 agent 那一页归登 `agents` 的那个功能（恰一个）：主区要它，在这里建好交给主区。
  const agentsOwners = MOUNTS.filter((m) => m.agents);
  if (agentsOwners.length !== 1) throw new Error(`main drawer needs exactly one agents page, got ${agentsOwners.length}`); // 我们自己代码的契约错
  const agentsPanel = agentsOwners[0].agents!();
  // overlay 开关只经路由（顶栏按钮 · 快捷键 · 命令面板同一口）。
  const overlays = new OverlayRouter();

  // 登记处的功能登的：各主题 · 新添的机器 · 栏顶入口 · 命令面板几条 · 设置窗改过 · 订阅登记好之后。
  const changedHandlers = new Map<Topic, ((origin: Machine, change: Changed) => void)[]>();
  const machinesAddedHandlers: ((added: readonly Machine[]) => void)[] = [];
  const appliedHandlers: (() => void)[] = [];
  const readyHandlers: (() => void)[] = [];
  // 栏顶那几颗点了做什么：壳自己接的几颗写在这里，功能登的经 `head` 补上（开页时每一颗都得有人接）。
  const headRun: Partial<Record<HeadId, (anchor: HTMLButtonElement) => void>> = {
    settings: (anchor) => void openSettingsWindow(anchor), // 开独立设置窗口；点了有反馈
  };
  // 命令面板那几条按功能记（每次交宿主一份）：面板里经 `pickCell` 按功能名与格名接在那个功能自己那一格（先后不因登记处改）。
  type CommandsFn = (hint: (action: string) => string | undefined) => Command[];
  const featureCommands: { readonly name: string; readonly commands: { readonly cell?: CommandCell; readonly fn: CommandsFn }[] }[] = [];
  const shellOf = (name: string): ShellHost => {
    const own = { name, commands: [] as { cell?: CommandCell; fn: CommandsFn }[] };
    featureCommands.push(own);
    return {
      main: { tabBar, stream: streamRoot },
      overlays,
      status: { el: status, lead: (el) => statusSpacer.before(el), chip: (el) => statusDivider.before(el), divider: statusDivider },
      agents: agentsPanel,
      onChanged: (topic, fn) => void changedHandlers.set(topic, [...(changedHandlers.get(topic) ?? []), fn]),
      onMachinesAdded: (fn) => void machinesAddedHandlers.push(fn),
      head: (id, run) => {
        headRun[id] = run;
      },
      runHead: (id, anchor) => headRun[id]?.(anchor),
      commands: (fn, cell) => void own.commands.push({ cell, fn }),
      settingsApplied: (fn) => void appliedHandlers.push(fn),
      ready: (fn) => void readyHandlers.push(fn),
    };
  };
  // 主区归登 `body` 的那个功能（恰一个）：先建好它，再把壳 ＋ 它交出来的那几样交给各功能 mount 一次（`features/mounts.ts`）。
  const bodies = MOUNTS.filter((m) => m.body);
  if (bodies.length !== 1) throw new Error(`main area needs exactly one body, got ${bodies.length}`); // 我们自己代码的契约错
  const body = bodies[0].body!(shellOf(bodies[0].name));
  const { tabs } = body;
  // 交各功能的只是主区给别人的那几样（会话流的处理 · 起步那一格只归 `main.ts` 调）。
  const surface: SessionsSurface = {
    tabs,
    needs: body.needs,
    sessionHead: body.sessionHead,
    headAnchor: body.headAnchor,
    chores: body.chores,
    firstRun: body.firstRun,
    onTabsChanged: body.onTabsChanged,
    needsFix: body.needsFix,
  };
  for (const m of MOUNTS) m.mount?.({ ...shellOf(m.name), ...surface });
  // 栏顶清单里每一颗都得有人接：登记处的功能登了入口却没在 mount 里接 ⇒ 开页当场说。
  for (const id of HEAD_IDS) if (!headRun[id]) throw new Error(`head entry ${id} has no run`); // 我们自己代码的契约错

  // 设置在独立窗口里：那边保存 / 改行为后广播 SETTINGS_APPLIED_EVENT → 这里重读并应用主题 ＋ 键位，各功能重读自己的（跨窗口回调够不到）。
  // 状态栏命令 chip 的键位刷新钩子：改键热应用后刷新 chip 上的键位（chip 创建时把重建函数赋进来）。
  let refreshCmdkChord: () => void = () => {};
  void listen(SETTINGS_APPLIED_EVENT, () => {
    for (const fn of appliedHandlers) fn(); // 栏顶那一排 · 行为 · 账号 chip …
    void loadTheme(); // 主题：loadTheme 内部 applyTheme
    // 键位：严格读 —— 读不成就留着此刻生效的那份（不拿空表把用户的键清回默认）。
    void readKeybindings().then(
      (kb) => {
        dispatcher.applyOverrides(kb); // 键位：热应用主窗口 dispatcher
        refreshCmdkChord(); // 键位变 → 同步刷新命令 chip 的 kbd（兑现「改键即变」）
      },
      (e: unknown) => console.warn("[main] 重读快捷键没成，留着当前生效的那份：", e),
    );
  });
  // 竖直 tab 栏右缘拖拽调宽（`tab-bar-width.ts`，宽度经 `LS_KEYS` ＋ `safeGet/safeSet` 记忆）。
  mountTabBarResizer();

  // 快捷键一览（`?` · 命令面板）：「改快捷键…」直达设置里快捷键那一节。
  const keysOverview = new KeysOverview({ editKeys: () => void openSettingsWindow(undefined, dest.KEYBINDINGS) });
  const toggleFullscreen = (): void => {
    const w = getCurrentWindow();
    void w
      .isFullscreen()
      .then((f) => w.setFullscreen(!f))
      .catch((e) => console.warn("toggle-fullscreen failed:", e));
  };

  // 命令面板（Ctrl+K）：打开那一刻现拼一份（分组 · 键位 · 可不可用由这里给，面板只排版）。
  const buildCommands = (): Command[] => {
    const chordHint = (id: string): string | undefined => {
      const raw = dispatcher.effectiveChord(id as Parameters<typeof dispatcher.effectiveChord>[0]);
      return raw ? KeybindingDispatcher.prettyChord(raw) : undefined;
    };
    // 登记处那个功能登的几条（按功能名与格名接在它那一格；不给格名 ⇒ 那个功能默认那一格；那个功能各台都不开 ⇒ 没有）。
    const commandsOf = (name: string, cell?: CommandCell): Command[] => pickOn(featureCommands, (o) => o.commands, name, cell).flatMap((c) => c.fn(chordHint));
    return [
      // 会话行 · 当前会话那几条 ·「打开」那一组开头的新建会话 · 存好的几组 · 历史 · 终端名单。
      ...commandsOf("sessions"),
      ...commandsOf("plan"),
      // 并排监控。
      ...commandsOf("sessions", "views"),
      ...commandsOf("bus"),
      ...commandsOf("screens"),
      { id: "open-settings", group: "open", icon: "settings", title: copyText("mobDrawer.settings.aria"), keywords: copyText("main.cmd.settingsKeywords"), hint: chordHint("app.open-settings"), run: () => void openSettingsWindow() },
      ...commandsOf("machines"),
      { id: "keys", group: "open", icon: "keyboard", title: copyText("main.cmd.keys"), keywords: copyText("main.cmd.keysKeywords"), hint: chordHint("app.keys"), run: () => keysOverview.open() },
      { id: "refresh", group: "open", icon: "refresh", title: copyText("main.cmd.refresh"), keywords: copyText("main.cmd.refreshKeywords"), run: () => tabs.refreshAll() },
      { id: "win-fullscreen", group: "window", icon: "fullscreen", title: copyText("main.cmd.fullscreen"), keywords: copyText("main.cmd.fullscreenKeywords"), hint: chordHint("app.toggle-fullscreen"), run: toggleFullscreen },
      { id: "win-minimize", group: "window", icon: "minimize", title: copyText("main.cmd.minimize"), keywords: copyText("main.cmd.minimizeKeywords"), hint: chordHint("app.minimize"), run: () => void getCurrentWindow().minimize() },
      tabBarManuallyFolded()
        ? { id: "tab-bar-fold", group: "window", icon: "sidebar", title: copyText("main.cmd.expandTabBar"), keywords: copyText("main.cmd.tabBarKeywords"), hint: chordHint("app.toggle-tab-bar"), run: toggleTabBarFold }
        : { id: "tab-bar-fold", group: "window", icon: "sidebar", title: copyText("main.cmd.collapseTabBar"), keywords: copyText("main.cmd.tabBarKeywords"), hint: chordHint("app.toggle-tab-bar"), run: toggleTabBarFold },
      { id: "zoom-in", group: "window", icon: "zoomIn", title: copyText("main.cmd.zoomIn"), keywords: copyText("main.cmd.zoomKeywords"), hint: chordHint("app.zoom-in"), run: () => stepZoom(1) },
      { id: "zoom-out", group: "window", icon: "zoomOut", title: copyText("main.cmd.zoomOut"), keywords: copyText("main.cmd.zoomKeywords"), hint: chordHint("app.zoom-out"), run: () => stepZoom(-1) },
      { id: "zoom-reset", group: "window", icon: "reset", title: copyText("main.cmd.zoomReset"), keywords: copyText("main.cmd.zoomKeywords"), hint: chordHint("app.zoom-reset"), run: () => stepZoom(0) },
      // 「账号」那一组。
      ...commandsOf("accounts"),
    ];
  };
  const commandBar = new CommandBarView(buildCommands);

  // 命令栏的可见入口：状态栏最右一个常驻 chip，图标 ＋「命令」＋ 真实键位（跟随 effectiveChord，改键即变 —— 见 refreshCmdkChord）；
  //   点它 = commandBar.toggle。
  {
    const cmdkHint = document.createElement("button");
    cmdkHint.type = "button";
    cmdkHint.className = "status-cmdk";
    cmdkHint.appendChild(icon("command", "compact"));
    const label = document.createElement("span");
    label.textContent = copyText("detail.label.command");
    cmdkHint.appendChild(label);
    // kbd 可重建：改键热应用后经 refreshCmdkChord 刷新。
    refreshCmdkChord = (): void => {
      cmdkHint.querySelector("kbd")?.remove();
      const chord = dispatcher.effectiveChord("app.open-command-bar");
      if (chord) {
        const kbd = document.createElement("kbd");
        kbd.textContent = KeybindingDispatcher.prettyChord(chord);
        cmdkHint.appendChild(kbd); // 未绑键（chord=null）则不显 kbd，chip 仍作点击入口
      }
    };
    refreshCmdkChord();
    cmdkHint.title = copyText("main.cmdk.hint");
    cmdkHint.addEventListener("click", () => {
      cmdkHint.classList.remove("first-run"); // 点过即消掉首运行高亮
      commandBar.toggle();
    });
    status.appendChild(cmdkHint); // 竖线之后：全局那几枚
    // 首次运行一次性微高亮（非模态），让新用户注意到这个角落入口；见过就不再亮。
    if (!safeGet(LS_KEYS.cmdkHintSeen)) {
      cmdkHint.classList.add("first-run");
      safeSet(LS_KEYS.cmdkHintSeen, "1");
    }
  }

  // ⚠ 只在主窗口挂：独立 viewer 窗与设置窗各走自己的入口（`entry-viewer.ts` / `entry-settings.ts`），不经过本文件。
  // 「配置里有个键没生效」在主窗口也要说得出来：没打开过设置的人看不到设置面板顶上那一条 ⇒ 状态栏一条非模态的指路。
  //   同一个组件两个挂点，那句话只住 `unknown-keys-notice.ts`；`createUnknownKeysBar()` 先用快照渲、再拿盘上那份重渲。
  //   这一挂点只由源码扫描盯着（main.ts 没有 DOM 判据台架），「挂没挂上」判不了。
  status.appendChild(createUnknownKeysBar());

  // 外链 + 代码块复制的全局 click 代理（主窗口 / 独立 viewer 窗口共用）
  installGlobalClickDelegation();

  // 快捷键走 KeybindingDispatcher 统一派发：窗口那几键在这里，作用于会话的那几键由主区那个功能绑。
  // 各 action 默认 chord 见 keybindings/actions.ts（功能的那几条登在各自的 `*-entries.ts`）；用户覆盖存 config.json
  // `keybindings` 字段。Esc 关弹层由 dispatcher 的 overlay stack 管理（settings /
  // history / tasks-panel 各自 push/pop）。
  dispatcher.bind("app.open-settings", () => void openSettingsWindow()); // 开独立设置窗口
  dispatcher.bind("app.open-command-bar", () => commandBar.toggle()); // Ctrl+K 命令栏
  dispatcher.bind("app.minimize", () => void getCurrentWindow().minimize());
  dispatcher.bind("app.toggle-fullscreen", toggleFullscreen);
  dispatcher.bind("app.keys", () => keysOverview.toggle());
  dispatcher.bind("app.zoom-in", () => stepZoom(1));
  dispatcher.bind("app.zoom-out", () => stepZoom(-1));
  dispatcher.bind("app.zoom-reset", () => stepZoom(0));
  dispatcher.bind("app.toggle-tab-bar", toggleTabBarFold);
  dispatcher.bind("app.undo", () => void undoLatest());

  // 先加载用户覆盖，再 start —— 避免 start 后 1-2ms 内按键走 default 而非用户值
  dispatcher.applyOverrides(await getKeybindings());
  dispatcher.start();
  await body.probe();

  // 会话内容经通道 `subscribe` 来：每台机器一条 `session-lines`（连同活卡 · 那几种 `changed`）。哪几台由本机后端的机器表说了算
  //   （`readMachineNames`：本机恒第一，远端是「连接这台」开着的那几台）。机器表变了（加 · 删 · 改名 · 开关）本机后端
  //   推 `changed/machines` ⇒ 再问、新来的补订、没了的退订（`bindEvents` 的 `machines`），不重启。
  // await：保证 listener 注册完成、会话流订阅在 monitor 那一侧登记好，再 emit frontend-ready
  // （它就是这些订阅的就绪点：后端先重发宣告、再按 credit 交留存、再对账 —— 顺序见 `event_replay·rs::ready_point`）。
  await bindEvents({
    ...body.events,
    // 那台的某样东西变了（主题表住后端）⇒ 照各功能登的分发（同一主题照登的先后）。
    onChanged: (origin, topic, change) => {
      for (const fn of changedHandlers.get(topic) ?? []) fn(origin, change);
    },
  }, {
    machines: {
      ask: readMachineNames,
      plan: (origin) => ({
        streams: [{ origin, kind: SESSION_LINES_KIND }],
        // 每台的活卡都住那台的常驻后端 ⇒ 每台都订（与会话行同一份机器清单）。
        liveCards: [origin],
        // 每台每个主题一条 `changed/<topic>`：订的就是登记处的功能登的那几个（账号清单 · 任务清单 · 额度 · 待答请求 · 会话清单 · 计划 …）。
        //   配置文件那一种只设置窗订。
        changed: [...changedHandlers.keys()].map((topic) => ({ origin, topic })),
      }),
      moved: (now, added, dropped) => {
        body.machinesMoved(now, added, dropped);
        if (added.length > 0) for (const fn of machinesAddedHandlers) fn(added);
      },
    },
  });
  // 订阅都登记好了：各功能补刷那一窗里可能漏的（账号 …）。
  for (const fn of readyHandlers) fn();
  // 各台开着哪几个插件（入口照它显隐）：先问一次，那台连上 · 断开 · 机器表改了再问。
  watchFeatures((each) => onMachineState((origin) => each(origin)));

  // 壳推来的出错（`monitor-error`，有哪几种见 `ui_error.rs::UiError`）→ 出错 toast
  bindErrorToast();

  // 起步那一格（上次所在的 tab：先读记忆、再等骨架）由主区建；它回的那个会话后端重放时先发。
  const lastActive = body.started();

  // 通知后端可以发了 —— 缓冲的行会被 flush 过来。payload 带上次所在 tab：后端重放按会话分组、那个 tab 的先发。
  window.__ccmPerf.frontendReadyEmit = performance.now();
  console.info(
    `[perf] emit frontend-ready @ ${window.__ccmPerf.frontendReadyEmit.toFixed(0)}ms`,
  );
  // `frontend-ready` 是方向相反的那个 payload（前端发、Rust 收）：类型生成自 `ui_contract.rs::FrontendReadyPayload`
  //   （容器级 `rename_all = "camelCase"` 出 `prioritySid`）。
  const frontendReady: FrontendReadyPayload = { prioritySid: lastActive };
  void emit(FRONTEND_READY, frontendReady);

  // 红绿灯的初始值随 `live` 成品一起在就绪点交（`activity` 那一格）。

  // 最大化 / 全屏后内容错位由 Rust 侧修（`src/frontend/shell/src/lib.rs` on_window_event：去抖后微调 webview 尺寸，
  //   强制 wry 重新 put_Bounds，把 WebView2 合成层钉回左上角）—— DOM 这一层够不着合成层偏移。
});
