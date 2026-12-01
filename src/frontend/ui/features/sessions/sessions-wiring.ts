/**
 * sessions 的 `body`：主窗口的主区（标签页栏 · 消息流 · 会话头 · 输入框 · 底部抽屉）整块由它建，建好交回 [`SessionsBody`]：
 * 别的功能 mount 时要的标签管理 · 需手动的账 · 会话头，与 `main.ts` 订会话流要的那几格（会话流的处理 · 机器表动了 · 起步那一格）。
 * 只在主窗口跑一次（`main.ts` 照 `features/mounts.ts` 先建它，再 mount 别的功能）；壳那几样（overlay 路由 · 状态栏落点 · 主题 · 命令面板）从 [`ShellHost`] 拿。
 */
import { emit, listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { copyText } from "../../copy-table";
import { unavailableSaid } from "../../control-said";
import { pushedProducts } from "../../changed-stream";
import { getBehavior } from "../../behavior";
import { flipBehavior } from "../../behavior-toggle";
import { destLabel, getTabBarHead, HEAD_IDS, headEntry, shownHead, type HeadId } from "../../global-dests";
import { isLocalOrigin, LOCAL, type Machine } from "../../ipc/origin";
import { dispatcher, KeybindingDispatcher } from "../../keybindings/registry";
import { failToast, toast } from "../../kit/toast";
import { LS_KEYS, safeGet, safeSet } from "../../local-storage";
import { onLocalBackend, onMachineState, onMachineUp } from "../../machine-feed";
import { MainDrawer } from "../../main-drawer";
import { MainEmpty } from "../../main-empty";
import { openSettingsWindow } from "../../open-settings";
import * as dest from "../../settings-dest";
import { RESYNC_DONE_EVENT } from "../../settings/events";
import type { ChoresMerged } from "../../generated/machines/ChoresMerged";
import type { FirstRun } from "../../generated/machines/FirstRun";
import type { ManualItem } from "../../generated/sessions/ManualItem";
import { onFeaturesMoved, type SessionsBody, type ShellHost } from "../../ui-feature";
import type { Command } from "../../views/command-bar";
import {
  AGENT_WINDOW_EVENT,
  AGENT_WINDOWS_ASK_EVENT,
  SHOW_RUN_CARD_EVENT,
  SWITCH_TO_SESSION_EVENT,
  type AgentWindowSaid,
  type ShowRunCard,
  type SwitchToSession,
} from "../../window-events";
import { AnswerBlock } from "./asks/answer-block";
import { answerNeeds } from "./asks/answer-reads";
import { NeedsTitle } from "./asks/needs-bar";
import { NeedsBook } from "./asks/needs-book";
import { StatusChores } from "./asks/status-chores";
import { activityOf, attachBlocked, frontBlocked, viewBlocked } from "./face-can";
import { GroupBook } from "./group-book";
import { HistoryView } from "./history/views/history";
import { FOCUS_SESSION_EVENT, openNewSession } from "./launch/new-session";
import { askFacts } from "./launch/new-session-reads";
import { openSession, setLaunchSlots } from "./launch/session-open";
import { openSetMenu, startSetCommand, type SetMenuHost } from "./launch/set-menu";
import { readMonitorBoard } from "./monitor-board-reads";
import { Composer } from "./record/composer";
import { REVEAL_RUN_EVENT } from "./record/cards/speaker-bar";
import { livePainter } from "./record/live-card-view";
import { outbox } from "./record/outbox";
import { recordFileWiring } from "./record/record-file-notice";
import { SAID_EDIT_EVENT, SaidEdit, type SaidAt } from "./record/said-edit";
import { CHANNEL_REWIND_OPTIONS } from "./record/session-queue";
import { TasksPanel } from "./record/tasks-panel";
import { sessionCommands } from "./session-commands";
import { SessionHead, type SessionHeadHost } from "./session-head";
import { hiddenPushed } from "./session-hidden";
import { switchModel, switchPermission } from "./session-writes";
import { StartupActive } from "./startup-active";
import { registerColdProbe } from "./startup-perf";
import { TabBarHead } from "./tab-bar-head";
import type { Tab } from "./tab-model";
import { renameTab } from "./tab-rename";
import { TabManager } from "./tabs";
import { TerminalPage, type Watched } from "./terminals/terminal-page";
import { endRows, readBoard } from "./terminals/terminals-board-reads";
import { openTerminalWindow } from "./terminals/terminal-window-open";
import { TerminalsView } from "./terminals/views/terminals-view";
import { GridMonitorView } from "./views/grid-monitor";

export function wireSessions(shell: ShellHost): SessionsBody {
  const { overlays } = shell;
  const { tabBar, stream: streamRoot } = shell.main;
  const status = shell.status.el;

  // 「待办 N」（有才出）：本机后端问到各台「文件与数据」、件数合计，与设置窗左栏同一个数。问谁由登记处的功能登（`chores`），登上那一刻问第一次。
  let choresRead: (() => Promise<ChoresMerged>) | null = null;
  const chores = new StatusChores({
    read: () => (choresRead ? choresRead() : Promise.reject(new Error("chores reader not mounted"))),
    open: () => void openSettingsWindow(undefined, dest.CHORES),
  });
  shell.status.lead(chores.el);
  // 一个会话都没有时正文区中央那一块：首屏那一句 ＋「开始用」卡（本机后端 `first-run`，只在这一处）。问谁 · 跳过找谁由登记处的功能登（`firstRun`）。
  let firstRun: { read(): Promise<FirstRun | null>; skip(): Promise<void> } | null = null;
  const empty = new MainEmpty({
    open: (go) => void openSettingsWindow(undefined, dest.firstRunGoOf(go)),
    skip: () => void firstRun?.skip().then(readStart, (e: unknown) => failToast(copyText("firstRun.head.skipFailed"), e, { level: "error" })),
  });
  streamRoot.appendChild(empty.el);
  const readStart = async (): Promise<void> => {
    if (firstRun) empty.readiness(await firstRun.read());
  };
  void getCurrentWindow()
    .onFocusChanged(({ payload: focused }) => {
      if (focused) {
        void chores.refreshAll();
        void readStart();
      }
    })
    .catch((e: unknown) => console.warn("[status-chores] 挂焦点监听失败：", e));

  // 这个会话的任务 · 子 agent：状态栏一枚 chip ＋ 底部抽屉里一页（抽屉在状态栏之上、主区底部，把消息流往上推）。
  const tasksPanel = new TasksPanel();
  shell.status.chip(tasksPanel.summaryElement);
  const agentsPanel = shell.agents;
  shell.status.chip(agentsPanel.summaryElement);
  // 终端页跟着当前标签页走（占位标签页显着时看它的那个终端）；`tabs` 在下面才建 ⇒ 先经两个口子取，建好了再接上。
  let activeTab: () => Tab | null = () => null;
  let watched: () => Watched | null = () => null;
  // 「终端」视图问哪几台：同会话流订的那几台（机器表变了跟着换）。
  let boardMachines: Machine[] = [LOCAL];
  const terminalPage = new TerminalPage({
    active: () => watched(),
    focusStream: () => {
      const el = activeTab()?.streamEl;
      if (!el) return;
      if (el.tabIndex < 0) el.tabIndex = -1;
      el.focus({ preventScroll: true });
    },
  });
  // 编辑已发的一句：卡上「编辑」冒上来的事件在这里接住；确认那一下交给终端页那一份待发（同编号重交 · 回执才算出去）。
  const saidEdit = new SaidEdit({
    options: CHANNEL_REWIND_OPTIONS,
    send: (origin, sid, text, rewind) => outbox.say(origin, sid, text, [], rewind),
  });
  document.addEventListener(SAID_EDIT_EVENT, (ev) => {
    const card = ev.target instanceof HTMLElement ? ev.target : null;
    if (card !== null) saidEdit.open(card, (ev as CustomEvent<{ at: SaidAt }>).detail.at);
  });
  // 顶层「终端」视图：各台的终端名单（本机后端合好的成品）＋ 同一个终端面部件，看名单里选中的那个终端。
  let boardWatched: Watched | null = null;
  const boardFace = new TerminalPage({ active: () => boardWatched, focusStream: () => {} });
  const terminalsView: TerminalsView = new TerminalsView({
    machines: () => boardMachines,
    read: readBoard,
    face: () => boardFace.el,
    watch: (w) => {
      boardWatched = w;
      boardFace.setVisible(w !== null);
      boardFace.sessionChanged();
    },
    end: (items) => endRows(items),
    reconnect: (origin) => tabs.reconnect(origin),
    goSession: (_origin, sid) => {
      terminalsView.close();
      tabs.switchTo(sid);
    },
    openWindow: (p) =>
      void openTerminalWindow({ origin: p.origin, terminal: p.row.terminal, name: p.row.name, title: p.row.title, windowTitle: p.row.window_title }),
    newSession: () => void openNewSession({}),
    newSessionOn: (origin) => void openNewSession({ origin }),
  });
  // 多 agent 并排监控：跨机器只读状态板（一屏看所有会话实时状态，点卡片跳会话；不派发、不驱动 agent）。
  // 格子照标签页快照画，版面（分组 · 先后 · 组头 · 顶上那一句）问本机后端；`tabs` 在下面才建 ⇒ 经口子取。
  const gridMonitorView = new GridMonitorView({
    snapshotSessions: () => tabs.snapshotSessions(),
    switchTo: (sid) => tabs.switchTo(sid),
    peekSession: (sid) => tabs.peekSession(sid),
    board: (picks) => readMonitorBoard(picks),
  });
  // 会话状态变了 · 机器连上断开 ⇒ 开着的「终端」视图 · 监控板再问一次（视图自己合批、关着不问）。
  const pokeBoard = (): void => {
    terminalsView.poke();
    gridMonitorView.poke();
  };
  const mainDrawer = new MainDrawer(tasksPanel, agentsPanel, terminalPage, () => (document.getElementById("app")?.clientHeight ?? window.innerHeight) - status.getBoundingClientRect().height);
  mainDrawer.dock.el.id = "bottom-drawer";
  document.getElementById("app")?.insertBefore(mainDrawer.dock.el, status);
  // 消息流里 agent 事件条的「打开窗口 ›」· 派出卡的卡头：开那个子运行自己的窗口（已开着 ⇒ 拉到前面）。
  document.addEventListener(REVEAL_RUN_EVENT, (e) => {
    const d = (e as CustomEvent<{ run?: unknown; tool?: unknown }>).detail;
    const sid = tabs.activeSessionId();
    if (sid === null) return;
    if (typeof d?.run === "string") void tabs.openRunWindow(sid, { run: d.run });
    else if (typeof d?.tool === "string") void tabs.openRunWindow(sid, { tool: d.tool });
  });

  // 启动时记住的那一格（上次所在的 tab）：只在那个会话出现时恢复、就绪前不许被覆盖、没等到就明说（`startup-active.ts`）。
  let startup: StartupActive | null = null;
  // 登记处的功能登的：会话头那一枚标 · 标签页集合变了 · 需手动那一行的修法。
  let headMark: SessionHeadHost["planMark"] = () => null;
  const tabsChangedHandlers: (() => void)[] = [];
  let needsFix: ((origin: Machine, item: ManualItem) => void) | null = null;
  // 「需手动」的账：各台 `sessions-needs` 整份、本机合好（入口 · 浮层 · Ctrl J · 窗口标题都读它）。
  const needsBook = new NeedsBook();
  // 组的账：本机后端问到各台的组并成一份（标签页栏的分组与固定照它画）。
  const groupBook = new GroupBook();
  // 本机后端起没起来（壳那一格）⇒ 机器条本机那一行：本机后端不在时没有成品可推，起不来那一句只有壳说得出。
  onLocalBackend((l) => tabs.localBackendChanged(l));
  // 各台的状态成品 ⇒ 栏底机器条 · 输入框（那台离线时名单淡着）；首屏那一句（各台报完了没有 · 哪几台还在连）也由本机后端合好随它推。
  onMachineState(
    (origin, m) => {
      tabs.machineChanged(origin, m);
      composer.machineChanged(origin, m);
      saidEdit.machineChanged(origin, m);
    },
    (f) => {
      empty.face(f);
      // 各台都报完了（本机后端照它的表算的）：别的台的宣告可能还在它们自己的流上 ⇒ 那一刻由 TabManager 认（`tabs.onAllListed`，下面挂）。
      if (f.allListed) tabs.markAllListed();
    },
  );
  // 那台接上了（起来时本机后端还在起 · 断开之后又连上）⇒ 接上之前问过它的那几处再问一次；终端页停在「那台断开」的实时自己重新订上。
  //   订着 `changed/<topic>` 的那几样（需手动 · 组 · 输入队 …）不在这里问：那台断开又接上，订阅原位收一格 `seen`（⇒ all）自己重问。
  onMachineUp((origin) => {
    terminalPage.machineUp(origin);
    boardFace.machineUp(origin);
    pokeBoard();
    void chores.refreshAll();
    if (isLocalOrigin(origin)) void readStart();
  });
  // 窗口标题的 N 同侧栏入口（后端合好的总数）。
  const paintNeedsTitle = (): void => needsTitle.observe(needsBook.windowTitle());

  // 会话头（主区顶上 40px）与「需手动」钉条（消息流底部）：只读当前 tab，做事经 `tabs` 那几条。
  const sessionHead = new SessionHead({
      active: () => tabs.activeTab(),
      openCwd: (sid) => tabs.openCwdOf(sid),
      front: (sid) => tabs.frontGated(sid),
      view: (sid) => tabs.viewTerminal(sid),
      find: () => tabs.openFind(),
      more: (anchor, sid, extra) => tabs.openMenuFor(anchor, sid, extra),
      menuItem: (sid, id) => tabs.menuItemFor(sid, id),
      displayItems: () => tabs.streamToggles(),
      tabOf: (sid) => tabs.tabOf(sid),
      switchTo: (sid) => tabs.switchTo(sid),
      resume: (anchor, sid) => tabs.openResumeFor(anchor, sid),
      switching: {
        active: () => tabs.activeTab(),
        facts: (origin) => askFacts(origin, null),
        send: (tab, kind, value, effort) => (kind === "model" ? switchModel(tab.origin, tab.sessionId, value, effort) : switchPermission(tab.origin, tab.sessionId, value)),
        unavailable: (origin, op) => unavailableSaid(origin, op),
        reread: (sid) => tabs.rereadFacts(sid),
        toast: (title, detail, level) => void toast(title, detail, { level }),
      },
      planMark: (tab) => headMark(tab),
  });
  document.getElementById("session-head")?.replaceWith(sessionHead.el);
  // 会话头上放哪几颗（`config.json` 的 `sessionHead.buttons`；没设过 ＝ 默认那一排，读到之前先照默认画）。
  void sessionHead.loadButtons().catch((e: unknown) => console.warn("[session-head] 读会话头按钮失败：", e));
  // 答题块（消息流底部、贴着聊天线末尾）：当前会话在等你时就地答；字与选项全照核心那一份 `needs.ask`（`answer-block.ts`）。
  const answerBlock = new AnswerBlock({
    active: () => tabs.activeTab(),
    answer: (tab, req) => answerNeeds(tab.origin, tab.sessionId, req),
    reread: (sid) => tabs.rereadFacts(sid),
    // 答题没交上是失败：有没有详情都按 error 级出（不自己很快消失）。
    toast: (title, detail) => void toast(title, "", detail ? { detail } : {}),
    room: (px) => {
      // 消息流底部给块让出它那么高；原来贴着底 ⇒ 让完还贴着底（最后那一行不被块盖住）。
      const was = streamRoot.style.getPropertyValue("--answer-room");
      const next = `${px}px`;
      if (was === next) return;
      const sc = streamRoot.querySelector<HTMLElement>(".stream.active");
      const atBottom = sc !== null && sc.scrollHeight - sc.scrollTop - sc.clientHeight < 8;
      streamRoot.style.setProperty("--answer-room", next);
      if (sc && atBottom) sc.scrollTop = sc.scrollHeight;
    },
  });
  streamRoot.appendChild(answerBlock.el);
  // 占位标签页那一页显着（它没有会话可说）。
  let slotOver = false;
  // 说一句（消息流底下、贴着流底）：跟着当前标签页走；答题块浮在它上面。
  const composer = new Composer({
    active: () => (slotOver ? null : tabs.activeTab()),
    resume: (sid) => {
      const origin = tabs.originOf(sid);
      return origin === null ? Promise.resolve(false) : openSession(origin, { what: { kind: "resume", sid }, local: isLocalOrigin(origin) });
    },
    focusStream: () => activeTab()?.streamEl.focus({ preventScroll: true }),
    room: (px) => streamRoot.style.setProperty("--composer-room", `${px}px`),
  });
  streamRoot.appendChild(composer.el);
  // 拖进来的文件：整个主区（消息流 ＋ 输入框）都收，进输入框那一排。
  composer.takeDrops(streamRoot);
  const needsTitle = new NeedsTitle((title) => {
    document.title = title;
    void getCurrentWindow().setTitle(title).catch((e: unknown) => console.warn("set title failed:", e));
  });

  /** 下面那一趟扇出重画排着没跑。 */
  let fanQueued = false;
  const tabs = new TabManager(
    tabBar,
    streamRoot,
    ({ total }) => {
      // tab 集合变了 ⇒ 登记处的功能先听（新出现的会话问一次轮换格 …；构造途中也会叫到这里）。
      for (const fn of tabsChangedHandlers) fn();
      empty.el.style.display = total > 0 ? "none" : "";
      // 会话头 · 「需手动」钉条 · 窗口标题：跟着标签页栏一起刷（构造途中也会叫到 ⇒ 排到下一拍）。
      // 同一拍里摘要变了几回只排一趟（排着的那一趟跑时读的是此刻的 tab）。
      if (fanQueued) return;
      fanQueued = true;
      queueMicrotask(() => {
        fanQueued = false;
        sessionHead.render();
        terminalPage.sessionChanged();
        paintTerminalActs();
        pokeBoard();
        answerBlock.render();
        composer.render();
        paintNeedsTitle();
      });
    },
    tasksPanel,
    agentsPanel,
  );
  // 各台都报完了（壳说过、且每台都在自己那条流上报完了：`tab-store.ts` 的 `AllListed`）⇒ 记住的那一格还没出现 ⇒ 明说。
  tabs.onAllListed = () => startup?.onAllListed();
  // 「需手动」的入口跳过来 ⇒ 焦点进答题块（块自己出现时不抢焦点）。
  tabs.onAnswerJump = (sid) => answerBlock.focusFor(sid);
  // 活卡的画法（带 `.module.css`）只由主窗口入口装进来 —— 理由见 `live-card-view.ts` 头注。
  tabs.setLivePainter(livePainter);
  // 分组与固定是后端的数据：接上组的账（`group-book.ts`），读回来就照它画；这扇窗自己的看法（收着的组，连隐藏组）住 `config.json`。
  tabs.attachGroups(groupBook);
  // 栏上的先后住后端（组的账那一份 `bar`），这里只拉回这扇窗收着的组。
  void tabs.loadCollections();

  // 拉窗没成那一条（底部条）的［接上终端］直达设置那一节。
  tabs.onConnectTerminal = () => void openSettingsWindow(undefined, dest.connectTerminalOf(LOCAL));
  tabs.onOpenHere = (sid) => {
    tabs.switchTo(sid);
    mainDrawer.open("terminal");
  };
  // 起新会话：在主窗口里起的先长出占位标签页、报到了换成真的；在设置 / 查看窗里起的点了［切过去］再切，先把主窗口拉到前面。
  // 别的起会话路（恢复 · cc-bus 派生 · 开窗 resume）在主窗口里发起的也走同一件占位标签页。
  setLaunchSlots((spec) => tabs.addLaunchSlot(spec));
  // 占位标签页那一页显着：会话头与真标签页的选中样子让开。
  tabs.onSlotShown = (on) => {
    slotOver = on;
    composer.render();
    sessionHead.el.toggleAttribute("data-slot-over", on);
    tabBar.toggleAttribute("data-slot-over", on);
    terminalPage.sessionChanged();
  };
  void listen<{ origin: string; sid: string }>(FOCUS_SESSION_EVENT, (e) => {
    const w = getCurrentWindow();
    void w.unminimize().then(() => w.setFocus()).catch(() => {});
    tabs.switchTo(e.payload.sid);
  });
  tabs.onViewTerminal = () => {
    terminalPage.sessionChanged();
    mainDrawer.dock.show("terminal");
  };

  // 用户手动切过 tab 后，迟到的宣告不补切抢焦点（用户的选择优先，记下此刻所在那一格）
  tabs.onManualSwitch = () => {
    startup?.onManualSwitch();
  };
  activeTab = () => tabs.activeTab();
  watched = () => tabs.watched();
  // 报错卡上去它的终端那两颗：当前会话的消息流根上标「能不能」（与会话头同一道），点了交 `tabs`。
  function paintTerminalActs(): void {
    const t = tabs.activeTab();
    if (!t) return;
    t.streamEl.dataset.canFront = frontBlocked(t.face) === null ? "1" : "0";
    t.streamEl.dataset.canAttach = attachBlocked(t.face) === null ? "1" : "0";
  }
  streamRoot.addEventListener("click", (e) => {
    const b = (e.target as HTMLElement | null)?.closest?.<HTMLElement>(".api-error-acts [data-act]");
    const sid = tabs.activeSessionId();
    if (!b || sid === null) return;
    if (b.dataset.act === "front") tabs.frontGated(sid);
    else if (b.dataset.act === "attach") void tabs.attachInTerminal(sid);
  });
  tabs.active.subscribe(() => {
    // 切了 tab ⇒ 会话头 · 「需手动」钉条 · 抽屉的终端页换成这一个（状态栏那几枚由登记处的功能自己订）。
    sessionHead.render();
    terminalPage.sessionChanged();
    paintTerminalActs();
    answerBlock.render();
    composer.render();
  });

  // 拉一次 behavior toggle 初值喂给 TabManager。
  // 设置面板改了之后会再调 applyBehavior 同步。
  void getBehavior().then((b) => tabs.applyBehavior(b));
  shell.settingsApplied(() => {
    void reloadHead(); // 栏顶那一排（设置页「栏顶按钮」改过）
    void getBehavior().then((b) => tabs.applyBehavior(b)); // 行为
  });

  // 设置窗「重新对齐」做完 ⇒ 标出那台上记录没了的固定条（不自动摘）。
  void listen<{ origin: string }>(RESYNC_DONE_EVENT, (e) => void tabs.flagPinsWithoutRecord(e.payload.origin));
  // 独立查看窗里点［切过去］· agent 窗口路径上点会话那一段 ⇒ 主窗口拉到前面、切到那个会话的标签页。
  void listen<SwitchToSession>(SWITCH_TO_SESSION_EVENT, (e) => {
    tabs.switchTo(e.payload.sessionId);
    const w = getCurrentWindow();
    void w.unminimize().then(() => w.setFocus()).catch(() => {});
  });
  // agent 窗口开了 / 关了 ⇒ 面板那一行与派出卡标「窗口已开」；主窗口（重新载入之后）先问一次哪些开着。
  void listen<AgentWindowSaid>(AGENT_WINDOW_EVENT, (e) => tabs.setRunWindow(e.payload.sessionId, e.payload.run, e.payload.open)).then(() =>
    emit(AGENT_WINDOWS_ASK_EVENT, {}).catch(() => {}),
  );
  // agent 窗口里「回到派出它的地方」（主会话派的）⇒ 主窗口拉到前面、切到那个会话、滚到那张派出卡。
  void listen<ShowRunCard>(SHOW_RUN_CARD_EVENT, (e) => {
    if (e.payload.in !== null) return;
    tabs.showRunCard(e.payload.sessionId, e.payload.tool);
    const w = getCurrentWindow();
    void w.unminimize().then(() => w.setFocus()).catch(() => {});
  });

  // 历史浏览器入口（HistoryView 自挂 body，fixed overlay）
  // 记录文件不见了 / 被改过 ⇒ 那个 tab 顶上说一句（只在主窗口接，理由见 `record-file-notice.ts`）。
  const recordFile = recordFileWiring((sid) => tabs.streamElOf(sid));
  const historyView = new HistoryView();
  // overlay 开关只经路由（顶栏按钮 · 快捷键 · 命令面板同一口）。
  overlays.register("history", historyView);
  // 删会话前看活不活：条目自己那一格可能是列表拉下来那一刻的，tab 栏是此刻的。
  historyView.liveInTabs = (sid) => tabs.isSessionLive(sid);
  // 「切过去」切到主窗口那个标签页。
  historyView.switchTo = (sid) => tabs.switchTo(sid);
  // 行菜单「隐藏 / 取消隐藏」交的隐藏组那一份记录，同标签栏：取组的账里 `kind = hidden` 那一组的。
  historyView.hiddenGroup = () => tabs.hiddenGroup();
  overlays.register("terminals", terminalsView);

  // 「需手动」：入口 · 浮层 · 窗口标题；点会话外那一行交登记处的功能修（入参 ＝ 那一项）。
  tabs.attachNeeds(needsBook, (origin, item) => needsFix?.(origin, item));
  needsBook.subscribe(() => {
    paintNeedsTitle();
    tabHead.more.dataset.needs = String(needsBook.plans().length > 0);
  });

  // 多 agent 并排监控（视图在上面建）。
  overlays.register("grid", gridMonitorView);

  // 栏顶那一排：照用户排的那一份摆入口清单里的那几颗（`tab-bar-head.ts` · 清单 `global-dests.ts` · 存 `tabBar.head`），⋯ 恒在最右。
  // ⋯ 挂琥珀点：计划那一侧有需手动的（`data-needs`）。点哪一颗做什么照各处登的（`shell.runHead`）。
  // 新建会话框起在此刻那个标签页的那台、那个目录；存好的几组 ＝ 那台的组菜单（`set-menu.ts`）。
  const hereNow = (): { origin: Machine; cwd?: string } => {
    const t = tabs.activeTab();
    return t ? { origin: t.origin, cwd: t.projectDir ?? undefined } : { origin: LOCAL };
  };
  const setHost: SetMenuHost = {
    newSession: () => void openNewSession(hereNow()),
    editSets: (name) => void openNewSession({ origin: hereNow().origin, set: name }),
  };
  shell.head("new", () => setHost.newSession());
  shell.head("sets", (anchor) => void openSetMenu(anchor, hereNow().origin, setHost));
  shell.head("history", () => overlays.toggle("history"));
  shell.head("grid", () => overlays.toggle("grid"));
  shell.head("terminals", () => overlays.open("terminals"));
  const tabHead = new TabBarHead({
    run: Object.fromEntries(HEAD_IDS.map((id) => [id, (anchor: HTMLButtonElement) => shell.runHead(id, anchor)])) as Record<HeadId, (anchor: HTMLButtonElement) => void>,
    chord: (id) => {
      const action = headEntry(id).action;
      const raw = action === null ? null : dispatcher.effectiveChord(action);
      return raw ? KeybindingDispatcher.prettyChord(raw) : undefined;
    },
    mount: (buttons, end) => tabs.mountHeadActions(buttons, end),
    edit: () => void openSettingsWindow(undefined, dest.TAB_BAR_HEAD),
  });
  // 摆的是此刻摆得出来的那几颗（登它的插件各台都不开 ⇒ 不摆）；各台开着哪几个一变就重摆。
  const reloadHead = (): Promise<void> => getTabBarHead().then((h) => tabHead.show(shownHead(h)));
  void reloadHead();
  onFeaturesMoved(() => void reloadHead());

  // 命令面板里分组那三条（作用于选中的 / 当前标签页）：新建分组 · 加入分组…（有组才列）· 移出分组（在组里才列）。
  const groupCommands = (): Command[] => {
    const g = tabs.groupCommandState();
    if (g === null) return [];
    const kw = copyText("main.cmd.groupKeywords");
    const out: Command[] = [{ id: "group-new", group: "current", icon: "list", title: copyText("tabMenu.collection.new"), keywords: kw, run: () => tabs.foundGroupFromCommand() }];
    if (g.groups > 0) out.push({ id: "group-join", group: "current", icon: "list", title: copyText("main.cmd.groupJoin"), keywords: kw, run: () => tabs.openGroupMenuFromCommand() });
    if (g.grouped > 0) out.push({ id: "group-leave", group: "current", icon: "list", title: copyText("tabMenu.collection.remove"), keywords: kw, run: () => tabs.leaveGroupFromCommand() });
    return out;
  };

  // 命令面板里拉前 · 看它的终端那两项：照当前标签页脸上那两格灰不灰，点了与会话头那两颗同一条路。
  const terminalCommands = (hint: (id: string) => string | undefined): Command[] => {
    const t = tabs.activeTab();
    const gate = (item: Command, why: string | null): Command => (why === null ? item : { ...item, disabled: why });
    const keywords = copyText("main.cmd.terminalKeywords");
    return [
      gate({ id: "front", group: "current", icon: "front", title: copyText("terminal.head.front"), keywords, hint: hint("terminal.bring-front"), run: () => tabs.frontActive() }, t ? frontBlocked(t.face) : ""),
      gate({ id: "terminal", group: "current", icon: "terminal", title: copyText("sessionHead.act.terminal"), keywords, hint: hint("panel.toggle-terminal"), run: () => tabs.viewActive() }, t ? viewBlocked(t.face) : ""),
    ];
  };

  // 命令面板里 sessions 那一格（排在最前）：会话行 · 当前会话那几条 ·「打开」那一组开头的新建会话 · 存好的几组。
  const buildCommands = (chordHint: (id: string) => string | undefined): Command[] => {
    const cur = tabs.activeSessionId();
    const curOrigin = cur === null ? null : tabs.originOf(cur);
    const cmds: Command[] = [];
    // 会话（空输入时只列在等人的那几行）：哪条进「待答请求」· 哪条进「需手动」照那本账的两列（核心分好），不照 `waiting`。
    const inOrder = tabs.tabsInOrder();
    const sessionRows = sessionCommands(inOrder, (sid) => tabs.switchTo(sid), (n) => chordHint(`tab.jump-${n}`), (sid) => void tabs.attachInTerminal(sid));
    cmds.push(...sessionRows.map((c, i) => {
      const g = needsBook.columnOf(inOrder[i].sessionId);
      return g ? { ...c, group: g } : c;
    }));
    if (cur !== null && curOrigin !== null) {
      cmds.push(
        { id: "find", group: "current", icon: "search", title: copyText("sessionHead.act.find"), keywords: copyText("main.cmd.findKeywords"), hint: chordHint("session.find"), run: () => tabs.openFind() },
        { id: "head-buttons", group: "current", icon: "sliders", title: copyText("sessionHead.edit.open"), hint: chordHint("sessionHead.edit"), run: () => sessionHead.openEditor() },
        { id: "toggle-tasks", group: "current", icon: "tasks", title: copyText("tasksPanel.page.title"), keywords: copyText("main.cmd.tasksKeywords"), hint: chordHint("panel.toggle-tasks"), run: () => mainDrawer.toggle("tasks") },
        { id: "toggle-agents", group: "current", icon: "agent", title: copyText("beProfile.slot.agent"), keywords: copyText("main.cmd.agentsKeywords"), hint: chordHint("panel.toggle-agents"), run: () => mainDrawer.toggle("agents") },
        { id: "pop-out", group: "current", icon: "popOut", title: copyText("history.menu.openWindow"), keywords: copyText("main.cmd.popOutKeywords"), hint: chordHint("tab.pop-out"), run: () => tabs.openActiveInNewWindow() },
        { id: "open-cwd", group: "current", icon: "folder", title: copyText("tabBarView.tab.cwdHint"), keywords: copyText("main.cmd.openCwdKeywords"), hint: chordHint("tab.open-cwd"), run: () => tabs.openActiveTabCwd() },
        // 拉前 · 看它的终端：一直列着，做不了灰着写那一句（与会话头那两颗同一道）。
        ...terminalCommands(chordHint),
        tabs.isPinned(cur)
          ? { id: "unpin", group: "current", icon: "pin", title: copyText("tabMenu.pin.unpin"), keywords: copyText("main.cmd.pinKeywords"), run: () => tabs.togglePin(cur) }
          : { id: "pin", group: "current", icon: "pin", title: copyText("tabMenu.pin.pin"), keywords: copyText("main.cmd.pinKeywords"), run: () => tabs.togglePin(cur) },
        // 改标题：栏上就地改（同双击标题 · 右键「改标题」，`tab-rename.ts`）。
        { id: "rename", group: "current", icon: "text", title: copyText("history.menu.rename"), run: () => {
          const t = tabs.activeTab();
          if (t) renameTab(t);
        } },
        ...groupCommands(),
        { id: "proc-expand", group: "current", icon: "expand", title: copyText("stream.proc.toggle"), keywords: copyText("main.cmd.procExpandKeywords"), hint: chordHint("session.toggle-process"), run: () => tabs.toggleProcessDefault() },
      );
    }
    cmds.push(
      {
        id: "new-session",
        group: "open",
        icon: "plus",
        title: copyText("main.cmd.newSession"),
        keywords: copyText("main.cmd.newSessionKeywords"),
        hint: chordHint("app.new-session"),
        run: () => setHost.newSession(),
      },
      startSetCommand(() => tabHead.anchorOf("sets"), () => hereNow().origin, setHost),
    );
    return cmds;
  };
  shell.commands(buildCommands);
  // 「打开」那一组里跟在存好的几组后面的历史 · 终端名单；并排监控接在计划之后（`views` 那一格）。
  shell.commands((hint) => [
    { id: "open-history", group: "open", icon: "history", title: copyText("main.cmd.openHistory"), keywords: copyText("main.cmd.historyKeywords"), hint: hint("app.toggle-history"), run: () => overlays.open("history") },
    { id: "open-terminals", group: "open", icon: "terminal", title: destLabel("terminals"), keywords: copyText("main.cmd.terminalsKeywords"), run: () => overlays.open("terminals") },
  ]);
  shell.commands(() => [
    { id: "open-grid", group: "open", icon: "grid", title: destLabel("grid"), keywords: copyText("main.cmd.gridKeywords"), run: () => overlays.open("grid") },
  ], "views");

  // sessions 的快捷键（默认键见 `sessions-entries.ts`；窗口那几键在 `main.ts`）。
  dispatcher.bind("app.toggle-history", () => overlays.toggle("history"));
  dispatcher.bind("tab.next", () => tabs.cycleActive(1));
  dispatcher.bind("tab.prev", () => tabs.cycleActive(-1));
  for (let i = 1; i <= 9; i++) {
    dispatcher.bind(`tab.jump-${i}` as const, () => tabs.jumpToIndex(i));
  }
  // 作用于当前会话的那几键：占位标签页那一页显着时让开（不落到底下那个真标签页）。
  const onSession = (id: Parameters<typeof tabs.shadowedBySlot>[0], fn: () => void): void =>
    dispatcher.bind(id, () => {
      if (!tabs.shadowedBySlot(id)) fn();
    });
  onSession("tab.close-archived", () => tabs.closeActiveIfArchived());
  onSession("tab.open-cwd", () => tabs.openActiveTabCwd());
  // 空闲时 Enter 进这一页的输入处：会话输入框；它收着（占位标签页）⇒ 抽屉里显着的终端页的输入框。
  // 打断这一轮：占位标签页显着时输入框收着（它的 `active` 回空），什么都不做。
  dispatcher.bind("composer.focus", () => composer.focus() || terminalPage.focus());
  dispatcher.bind("session.interrupt", () => composer.stopTurn());
  dispatcher.bind("asks.next", () => tabs.jumpToNext("answerable"));
  dispatcher.bind("manual.next", () => tabs.jumpToNext("manual"));
  onSession("tab.pop-out", () => tabs.openActiveInNewWindow());
  // 会话内查找（大纲同一块面板）；历史查看器开着时落在它上面（它盖在 tab 上）。
  dispatcher.bind("sessionHead.edit", () => sessionHead.openEditor());
  dispatcher.bind("session.find", () => {
    if (!historyView.openFind() && !tabs.shadowedBySlot("session.find")) tabs.openFind();
  });
  onSession("session.toggle-process", () => tabs.toggleProcessDefault());
  onSession("session.prev-turn", () => tabs.stepTurn(-1));
  onSession("session.next-turn", () => tabs.stepTurn(1));
  onSession("terminal.bring-front", () => tabs.frontActive());
  // Ctrl+` 收放：抽屉此刻正开着终端页 ⇒ 收起；否则开当前标签页的终端页（同会话头「看它的终端」）。
  onSession("panel.toggle-terminal", () => (mainDrawer.dock.current === "terminal" ? mainDrawer.toggle("terminal") : tabs.viewActive()));
  dispatcher.bind("app.new-session", () => setHost.newSession()); // Ctrl+N 新建会话（同栏顶「＋」）
  onSession("tab.context-menu", () => tabs.openActiveMenu());
  // 标签页栏里（焦点在栏里）：挪一格 · 出组 · 与上一个成组 · 改分组名；F6 主区 ↔ 栏。
  dispatcher.bind("tabBar.move-up", () => tabs.moveFocused(-1));
  dispatcher.bind("tabBar.move-down", () => tabs.moveFocused(1));
  dispatcher.bind("tabBar.leave-group", () => tabs.leaveFocused());
  dispatcher.bind("tabBar.join-prev", () => tabs.joinPrevFocused());
  dispatcher.bind("tabBar.rename", () => tabs.renameFocused());
  dispatcher.bind("tabBar.focus-cycle", () => tabs.cycleFocus());
  onSession("session.to-bottom", () => tabs.toBottom());
  dispatcher.bind("panel.toggle-tasks", () => mainDrawer.toggle("tasks"));
  dispatcher.bind("panel.toggle-agents", () => mainDrawer.toggle("agents"));
  // 翻完说一句、并告诉设置窗（`behavior-toggle.ts`）。
  dispatcher.bind("behavior.toggle-auto-follow", () => void flipBehavior("autoFollowUserActive", (b) => tabs.applyBehavior(b)));
  dispatcher.bind("behavior.toggle-bring-monitor", () => void flipBehavior("bringMonitorToFrontOnUserActive", (b) => tabs.applyBehavior(b)));

  // 只在 DEV 的 E2E 探针（冷开抖动采样 ＋ Ctrl+Alt+F9 状态快照 → fe_perf 日志）：生产构建整支被 vite 消掉；热键不进 keybindings 登记。
  // 须在 bindEvents 之前就绪（冷起补读紧随 frontend-ready）：抖动探针跨在冷起补读上（`startup-perf.ts` 起停）。`main.ts` 装好键位之后、订会话流之前等它。
  const probe = async (): Promise<void> => {
    if (!import.meta.env.DEV) return;
    try {
      const e2eProbe = await import("../../e2e-probe");
      registerColdProbe({ start: e2eProbe.startColdJitterProbe, stop: () => e2eProbe.stopColdJitterProbe() });
      e2eProbe.registerSnapshotHotkey(
        () => tabs.debugSnapshot(),
        () => tabs.debugSessionsSnapshot(), // 全会话状态出口（Ctrl+Alt+F10 / 中键账号 chip）
      );
    } catch (e) {
      console.warn("[e2e-probe] 加载失败(不影响功能):", e);
    }
  };

  // 会话那几个主题（那台的某样东西变了 ⇒ 各管各的重问）：任务清单 ⇒ 重问 `tasks-list` · 需手动 ⇒ 会话事实与那本账 ·
  //   会话清单 ⇒ 历史页开着就再问 · 组 ⇒ 组的账 · 隐藏那一格 ⇒ 当场换上。
  shell.onChanged("tasks", (origin, change) => {
    // 帧里带了那个会话的清单（同 `tasks-list` 的应答）⇒ 直接落账；没带 / 可能漏了 ⇒ 重问。
    const p = pushedProducts(change, "tasks");
    for (const [sid, list] of p.got) if (sid !== null) tabs.updateTasks(sid, list);
    const ask = p.ask.filter((s): s is string => s !== null);
    if (p.all || ask.length > 0 || p.ask.includes(null)) tabs.refreshTasks(origin, ask, p.all || p.ask.includes(null));
  });
  shell.onChanged("needs", (origin, change) => {
    // 那台的需手动可能变了（那台只这一个铃）：带会话的 ⇒ 重问它的会话事实（答题块跟着换）；可能漏了 ⇒ 这台的都问一次；
    //   每一声都重问那台的需手动整份（接手的会话停了可能多一条；连着来的各自合成一问）。
    if (change.all) tabs.rereadFactsOn(origin);
    for (const c of change.cells) if (c.key !== null) tabs.rereadFacts(c.key);
    needsBook.poke();
  });
  // 那台的会话清单动了 ⇒ 历史页开着就再问那一台。
  shell.onChanged("history_list", (origin) => historyView.onListMoved(origin));
  // 那台的组那一片动了（那台有组员的组 · 那台会话进出组 · 固定）⇒ 组的账重问（连着来的合成一问）。
  shell.onChanged("groups", () => groupBook.poke());
  // 会话隐藏那一格变了（单个点的 · 规则改了）：帧里带着那一格 ⇒ 当场换上、挪进挪出；没带 ⇒ 等那台重宣告（重连时整份再来）。
  shell.onChanged("session_hidden", (_origin, change) => {
    for (const [sid, h] of hiddenPushed(change)) tabs.setHidden(sid, h);
  });

  return {
    tabs,
    needs: needsBook,
    sessionHead: {
      render: () => sessionHead.render(),
      mark: (fn) => {
        headMark = fn;
      },
    },
    headAnchor: (id) => tabHead.anchorOf(id),
    chores: (read) => {
      choresRead = read;
      void chores.refreshAll();
    },
    firstRun: (src) => {
      firstRun = src;
      void readStart();
    },
    onTabsChanged: (fn) => void tabsChangedHandlers.push(fn),
    needsFix: (fn) => {
      needsFix = fn;
    },
    events: {
      // 前端按 seq 排进 timeline，不分重放 / 实时
      onLine: (e) => {
        tabs.onLine(e);
        recordFile.afterLine(e.session_id); // 又来了一行 ⇒ 「记录文件不见了」那一句收掉
      },
      // 那台说的整份脸（宣告 · 活动 · 去向三帧都带）。
      // 进出「需手动」· 停了不在这里判：那台照它的活会话表推 `changed {needs}`（上面 `needs` 那一支）。
      onSessionFace: (sessionId, face) => {
        tabs.onFace(sessionId, face);
        gridMonitorView.poke(); // 组内先后跟着脸上的序走（后端排）
        // 开着编辑框的那条会话忙闲一变 ⇒ 它再问一次退法（只交脸上那一格，在不在干活归那台判）。
        saidEdit.activity(sessionId, activityOf(face));
      },
      onSessionName: (sessionId, label, title) => tabs.updateName(sessionId, label, title),
      // 某台机器的活会话清单报完了。
      onOriginSessionsListed: (origin) => tabs.markOriginSeen(origin),
      // 活卡（会话流 `session-live-card`，后端拼好的成品）照画；那台看不见了 ⇒ 活卡全撤。
      onLiveCard: (e) => tabs.onLiveCard(e),
      onSessionRuns: (p) => {
        tabs.onSessionRuns(p);
        gridMonitorView.poke(); // 顶上那一句数着在跑的 agent（后端数）
      },
      onSessionBranch: (p) => tabs.onSessionBranch(p),
      onLiveCardsLost: (origin) => tabs.dropLiveCards(origin),
      // 记录文件不见了 / 被改过已从头重读 ⇒ 那个 tab 顶上说一句。
      onSessionFileNotice: (sessionId, change, said) => {
        tabs.onRecordFileReread(sessionId, change); // 从头重读 ⇒ tab 整份重来（先重来、再在新的流容器上说那一句）
        recordFile.onSessionFileNotice(sessionId, change, said);
      },
      // 本机会话宣告：没有 Tab（运行中途新出现的本地会话）→ 建骨架：bg 会话的 kind / name 只从这里来（首行建的 tab 不带 kind）。
      onSessionStarted: (sessionId, meta) => {
        // 没有就建骨架；已有（固定的 / 已结束的）就对齐后端给的项目目录（又活了那张脸随宣告紧跟着到）。
        tabs.createSkeletonTab(sessionId, meta.projectDir || null, LOCAL, meta.background, meta.hidden);
        // 本机骨架也在就绪点才到（与远端同一条路）⇒ 上次所在 tab 是本机会话时同样在这里补切。
        startup?.onAppeared(sessionId);
      },
      // 成批的那一段走批模式（惰性高亮），结束时 flush。
      onBatchStart: () => tabs.onBatchStart(),
      onBatchEnd: () => tabs.onBatchEnd(),
      // 远端会话宣告 → 骨架 Tab，附项目目录 / kind：叫什么随后由会话事实那一格交来（后端定，后台的 pidfile 名也在里头）。
      onRemoteSessionAdded: (sessionId, origin, meta) => {
        tabs.createSkeletonTab(
          sessionId,
          meta.projectDir || null,
          origin,
          meta.background,
          meta.hidden,
        );
        // 上次所在 tab 是远端会话时在此补切（应用一次即清）。
        startup?.onAppeared(sessionId);
      },
      // 那台机器的会话流丢了几格 ⇒ 那台的每个 tab 按行号补（`TabManager.onStreamGap`）。
      onStreamGap: (origin) => tabs.onStreamGap(origin),
      // 一个会话刚进了那台那条流的「在看」名单 ⇒ 没在看那段没上流的补上（`TabManager.onSessionWatch`）。
      onSessionWatch: (origin, p) => tabs.onSessionWatch(origin, p),
      // 一个会话在这条连接上的未读变了（那台后端写好的字）⇒ 照摆（`TabManager.onSessionUnread`）。
      onSessionUnread: (origin, sid, said) => tabs.onSessionUnread(origin, sid, said),
    },
    probe,
    machinesMoved: (now, added, dropped) => {
      // 「没回来的组员」等每台都在自己那条流上报完了才认（后端那一刻先到了也不算）。
      tabs.setMachines(now);
      boardMachines = [...now];
      pokeBoard();
      // 需手动 · 组：本机后端照它的表问到各台，表变了再问一次。
      if (added.length > 0 || dropped.length > 0) {
        void needsBook.again();
        void groupBook.again();
      }
    },
    started: () => {
      // 先读记忆再建骨架：骨架（会话流里的 `live` 成品，在 `frontend-ready` 的就绪点才到）一建出来就可能经 switchTo 写回 localStorage，读晚了就把记忆覆写掉。
      // 启动 active = 上次所在 tab：此刻还没有骨架 ⇒ 挂 pending，等它的 `live` 到达时补切（本机 `onSessionStarted` ·
      //   远端 `onRemoteSessionAdded` 两处同一段；应用一次即清，30 s 之后不再抢焦点）。
      const lastActive = safeGet(LS_KEYS.lastActiveSid);
      startup = new StartupActive(lastActive, !!lastActive && tabs.hasTab(lastActive), {
        switchTo: (sid) => tabs.switchTo(sid, "auto"),
        holdMemory: (hold) => {
          tabs.persistLastActive = !hold;
        },
        rememberCurrent: () => {
          const cur = tabs.activeSessionId();
          if (cur) safeSet(LS_KEYS.lastActiveSid, cur);
        },
        sayGone: (sid) =>
          toast(copyText("startupActive.gone.title"), copyText("startupActive.gone.body", { sid: sid.slice(0, 8) }), {
            level: "info",
          }),
      });
      // 那一刻要是在它之前就到了（就绪点之前的重放）⇒ 当场补上。
      if (tabs.allListed) startup.onAllListed();
      return lastActive;
    },
  };
}
