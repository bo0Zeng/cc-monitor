// 主窗口剩下的几处行为：状态栏两块浮层（任务 · 子 agent）· tab 右键菜单（躲窗口边 · 关得掉已结束的 · 说不清的不当已结束）·
// 栏顶「文件」选单 · 命令面板里的机器名 · 命令卡展开显示命令本身。
// 行为口径：同一时刻同一层只开一块；看得见 ⇔ 在 Esc 弹层栈上，Esc 一次只关最上一层；浮层躲窗口边、贴边内缩 8px；
// 收起后看不见的动作在右键菜单里有；「说不清」是一个单独的状态，不并进「已结束」。
import { fmtDur } from "../../../src/frontend/ui/duration-format";
import * as durationFormatModule from "../../../src/frontend/ui/duration-format";
import { owned } from "../../test-support/owned-tab-manager.ts";
import { buildStepLine, middleEllipsis, paintWaiting, settleStepLine, stateOf, stepRight } from "../../../src/frontend/ui/features/sessions/record/cards/step-line";
import * as stepLineModule from "../../../src/frontend/ui/features/sessions/record/cards/step-line";
import { applyNotices } from "../../../src/frontend/ui/features/sessions/record/cards/speaker-bar";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { REPO_ROOT } from "../../test-support/repo-root";
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn().mockResolvedValue(undefined) }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openPath: vi.fn().mockResolvedValue(undefined) }));
// TabManager 的重协作者换成空壳（流 · 时间线 · 分支折叠）。
vi.mock("../../../src/frontend/ui/features/sessions/record/stream", () => ({
  MessageStream: class {
    contentElement = document.createElement("div");
    park(): void {}
    trailerElement = document.createElement("div");
    get stuckToBottom(): boolean {
      return true;
    }
    insertNode(): void {}
    batchInsert(fn: () => void): void {
      fn();
    }
    scrollToBottom(): void {}
    dispose(): void {}
  },
}));
vi.mock("../../../src/frontend/ui/features/sessions/record/record-timeline", () => ({
  RecordTimeline: class {
    _seqs = new Set<number>();
    _maxSeq = -Infinity;
    constructor(_s: unknown) {}
    insert(e: { seq: number }): void {
      this._seqs.add(e.seq);
    }
    removeByElement(): void {}
    dispose(): void {}
    get size(): number {
      return this._seqs.size;
    }
    get maxSeq(): number {
      return this._maxSeq;
    }
  },
}));
vi.mock("../../../src/frontend/ui/features/sessions/record/tasks-panel", async (orig) => ({
  ...(await orig<typeof import("../../../src/frontend/ui/features/sessions/record/tasks-panel")>()),
  fetchSessionTasks: vi.fn().mockResolvedValue([]),
}));
// 栏顶「文件」：本机 ＋ 两台可去的机器；开文件窗口记一笔。
const files = vi.hoisted(() => ({ opened: [] as string[] }));
vi.mock("../../../src/frontend/ui/features/machines/remote-config", async (orig) => {
  const cfg = () =>
    Promise.resolve({
      hosts: ["pi", "gpu"].map((label) => ({ name: label, host: { label, host: label, port: 22, user: "u", keyPath: "", addresses: [], jump: "", connect: true } })),
    });
  return {
    ...(await orig<typeof import("../../../src/frontend/ui/features/machines/remote-config")>()),
    readRemoteConfig: cfg,
    askRemoteConfig: cfg,
  };
});
vi.mock("../../../src/frontend/ui/features/files/file-window", () => ({
  openFileWindow: (name: string) => {
    files.opened.push(name);
    return Promise.resolve();
  },
}));

// 行为开关读写换成内存里的一份；广播记一笔。
// `readFails` 置上 ⇒ 严格读（`readBehavior`）读不成；`setBehavior` 收的是补丁（只交拨的那几个键）。
const behavior = vi.hoisted(() => ({ now: {} as Record<string, unknown>, saved: [] as Record<string, unknown>[], readFails: false }));
vi.mock("../../../src/frontend/ui/behavior", async (orig) => ({
  ...(await orig<typeof import("../../../src/frontend/ui/behavior")>()),
  getBehavior: () => Promise.resolve({ ...behavior.now }),
  readBehavior: () => (behavior.readFails ? Promise.reject(new Error("读坏了-xyz")) : Promise.resolve({ ...behavior.now })),
  setBehavior: (b: Record<string, unknown>) => {
    behavior.saved.push(b);
    behavior.now = { ...behavior.now, ...b };
    return Promise.resolve();
  },
}));
vi.mock("@tauri-apps/api/event", () => ({ emit: vi.fn(() => Promise.resolve()), listen: vi.fn(() => Promise.resolve(() => {})) }));

import { emit } from "@tauri-apps/api/event";
import { flipBehavior } from "../../../src/frontend/ui/behavior-toggle";
import { dispatcher, type OverlayHandle } from "../../../src/frontend/ui/keybindings/registry";
import { NO_TASKS, TasksPanel, type TaskEntry } from "../../../src/frontend/ui/features/sessions/record/tasks-panel";
import type { TasksList } from "../../../src/frontend/ui/generated/sessions/TasksList";
import { AgentsPanel } from "../../../src/frontend/ui/features/sessions/agents-panel";
import { MainDrawer } from "../../../src/frontend/ui/main-drawer";
import { TerminalPage, type TerminalReads } from "../../../src/frontend/ui/features/sessions/terminals/terminal-page";
import { closeMenu, openMenu } from "../../../src/frontend/ui/kit/menu";
import { TabManager, type Tab } from "../../../src/frontend/ui/features/sessions/tabs";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { announced, goldenFace } from "../../test-support/session-faces";
import type { TabStore } from "../../../src/frontend/ui/features/sessions/tab-store";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { machineName } from "../../../src/frontend/ui/ipc/chan-caller";
import { openSftpFromTopbar } from "../../../src/frontend/ui/features/machines/sftp-host-picker";
import { sessionCommands } from "../../../src/frontend/ui/features/sessions/session-commands";
import { renderMessage, type RenderContext } from "../../../src/frontend/ui/features/sessions/record/cards/index";
import type { LineRecord } from "../../../src/frontend/ui/generated/sessions/LineRecord";
import type { RunInfo } from "../../../src/frontend/ui/generated/RunInfo";
import type { RunTable } from "../../../src/frontend/ui/features/sessions/record/runs";
import { copyPattern } from "../../test-support/copy-pattern";

const inside = (tm: TabManager): { store: TabStore } => tm as unknown as { store: TabStore };

function makeTabs(sids: readonly string[], origin: string = LOCAL): TabManager {
  const bar = document.createElement("div");
  const root = document.createElement("div");
  document.body.append(bar, root);
  const tm = owned(announced(new TabManager(bar, root)));
  for (const sid of sids) tm.ensureTab(sid, `/w/${sid}`, `/p/${sid}.jsonl`, origin as never);
  return tm;
}

function esc(): void {
  const t = document.activeElement ?? document.body;
  t.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true, cancelable: true }));
}

const shown = (el: HTMLElement): boolean => el.isConnected && el.style.display !== "none";

/** 栈底垫一层，记它收到几下 Esc（判「这一下 Esc 有没有越过上面那层」）。 */
function floor(): OverlayHandle & { hits: number } {
  const h = { hits: 0, handleEsc: () => void h.hits++ } as OverlayHandle & { hits: number };
  dispatcher.pushOverlay(h);
  return h;
}

beforeEach(() => {
  document.body.innerHTML = "";
  localStorage.clear();
  dispatcher.applyOverrides({});
  dispatcher.start();
});

const task = (id: string): TaskEntry => ({ id, subject: `任务 ${id}`, status: "pending", statusText: "甲态", blocks: [] });
/** 任务清单那一份：chip 的字是后端写好的（这里只造一句占位，界面照摆）。 */
const tasksOf = (tasks: TaskEntry[], chip = "任务枚"): TasksList => ({ tasks, chip, hint: "" });
const run = (id: string): RunInfo => ({ run: id, state: "running", label: `子 ${id}`, kind: null, tool: null, last: null }) as unknown as RunInfo;
/** 运行表那一份：chip 的字 `summary` 是后端写好的（没有子运行 ⇒ 不上线）。 */
const runs = (list: RunInfo[], summary?: string): RunTable => ({
  runs: list,
  groups: { running: [], recent: list.map((r) => r.run), older: [] },
  ...(summary === undefined ? {} : { summary }),
});

const NO_TERMINALS: TerminalReads = { list: async () => [], shot: async () => ({ lines: [], text: "", screen: "", atText: "" }), send: async () => ({ result: "delivered", note: "S-delivered", acts: [] }), follow: () => ({ stop: () => {} }) };

function mountPanels(): { tasks: TasksPanel; agents: AgentsPanel; drawer: MainDrawer } {
  const tasks = new TasksPanel();
  const agents = new AgentsPanel();
  const term = new TerminalPage({ active: () => null, focusStream: () => {} }, NO_TERMINALS);
  const drawer = new MainDrawer(tasks, agents, term, () => 800);
  document.body.append(tasks.summaryElement, agents.summaryElement, drawer.dock.el);
  return { tasks, agents, drawer };
}

describe("状态栏这个会话的几枚：字从文案表来，没内容就不渲染", () => {
  it("★ 任务那一枚照抄清单写好的 chip · agent 那一枚照抄运行表写好的字 · 没有就不渲染", () => {
    const { tasks, agents } = mountPanels();
    tasks.setSession("s", tasksOf([task("1"), task("2")], "任务 2/4"));
    expect([tasks.summaryElement.textContent, shown(tasks.summaryElement)]).toEqual(["任务 2/4", true]);
    agents.setSession("s", runs([run("r1"), { ...run("r2"), state: "done" } as RunInfo], "核心·agent 2 · 1 在跑"));
    expect(agents.summaryElement.textContent).toBe("核心·agent 2 · 1 在跑");
    agents.setSession("s", runs([{ ...run("r1"), state: "done" } as RunInfo, { ...run("r2"), state: "done" } as RunInfo], "核心·agent 2"));
    expect(agents.summaryElement.textContent).toBe("核心·agent 2");
    tasks.setSession("t", NO_TASKS);
    agents.setSession("t", runs([]));
    expect([shown(tasks.summaryElement), shown(agents.summaryElement)]).toEqual([false, false]);
  });
});

describe("底部抽屉：任务 · agent 共用一个；看得见 ⇔ 在 Esc 弹层栈上", () => {
  const open = (d: MainDrawer): string | null => (d.dock.el.hidden ? null : d.dock.current);
  const tabText = (d: MainDrawer): string[] => [...d.dock.el.querySelectorAll("[role=tab]")].map((b) => b.textContent ?? "");
  const pageOf = (d: MainDrawer): string => d.dock.el.querySelector<HTMLElement>("[role=tabpanel]:not([hidden])")?.textContent ?? "";

  it("★ 点 chip 开到那一页；开着点另一枚 ⇒ 换页不关；点当前那枚 ⇒ 收起；页签就是 chip 的字", () => {
    const { tasks, agents, drawer } = mountPanels();
    tasks.setSession("s", tasksOf([task("1")], "任务 0/1"));
    agents.setSession("s", runs([run("r1")], "核心·agent 1 · 1 在跑"));
    expect(open(drawer)).toBeNull();
    tasks.summaryElement.click();
    expect([open(drawer), tasks.summaryElement.getAttribute("aria-expanded")]).toEqual(["tasks", "true"]);
    expect(tabText(drawer)).toEqual(["任务 0/1", "核心·agent 1 · 1 在跑", copyText("mobDrawer.item.terminal")]);
    agents.summaryElement.click();
    expect([open(drawer), tasks.summaryElement.getAttribute("aria-expanded"), agents.summaryElement.getAttribute("aria-expanded")]).toEqual(["agents", "false", "true"]);
    agents.summaryElement.click();
    expect(open(drawer)).toBeNull();
  });

  it("★ 一下 Esc 收起（不越过下面那层）；收着时 Esc 落到下面那层", () => {
    const below = floor();
    const { tasks, drawer } = mountPanels();
    tasks.setSession("s", tasksOf([task("1")]));
    drawer.toggle("tasks");
    esc();
    expect([open(drawer), below.hits]).toEqual([null, 0]);
    esc();
    expect(below.hits).toBe(1);
    dispatcher.popOverlay(below);
  });

  it("★ 切到没有内容的会话：抽屉照开、页里写空态（不藏），Esc 照样收它；页签退成页名", () => {
    const below = floor();
    const { tasks, agents, drawer } = mountPanels();
    tasks.setSession("a", tasksOf([task("1")]));
    drawer.toggle("tasks");
    tasks.setSession("b", NO_TASKS);
    agents.setSession("b", runs([]));
    expect(open(drawer)).toBe("tasks");
    expect(pageOf(drawer)).toBe(copyText("tasksPanel.page.empty"));
    expect(tabText(drawer)).toEqual([copyText("tasksPanel.page.title"), "agent", copyText("mobDrawer.item.terminal")]);
    esc();
    expect([open(drawer), below.hits]).toEqual([null, 0]);
    dispatcher.popOverlay(below);
  });

  it("★ 开没开、开哪页、多高记在本机：下次启动照上次；读不懂的格回到收着 · 240", () => {
    const a = mountPanels();
    a.drawer.toggle("agents");
    expect(JSON.parse(localStorage.getItem("cc-monitor.bottom-drawer") ?? "{}")).toEqual({ page: "agents", height: 240 });
    const b = mountPanels();
    expect(open(b.drawer)).toBe("agents");
    expect(b.drawer.dock.el.style.height).toBe("240px");
    a.drawer.toggle("agents");
    expect(JSON.parse(localStorage.getItem("cc-monitor.bottom-drawer") ?? "{}").page).toBeNull();
    localStorage.setItem("cc-monitor.bottom-drawer", '{"page":"bogus","height":12}');
    const c = mountPanels();
    expect([open(c.drawer), c.drawer.dock.el.style.height]).toEqual([null, "240px"]);
    b.drawer.dock.close();
  });

  it("★ 拖上边缘调高：夹在 120 到主区一半之间、记住；双击回到 240；键盘 ↑ 加 16", () => {
    const { drawer } = mountPanels();
    drawer.toggle("tasks");
    const edge = drawer.dock.el.querySelector<HTMLElement>("[role=separator]")!;
    const rect = vi.spyOn(drawer.dock.el, "getBoundingClientRect").mockReturnValue({ height: 240 } as DOMRect);
    const ptr = (type: string, clientY: number): void => {
      const e = new MouseEvent(type, { button: 0, clientY, bubbles: true });
      Object.defineProperty(e, "pointerId", { value: 1 });
      edge.dispatchEvent(e);
    };
    ptr("pointerdown", 500);
    ptr("pointermove", 300);
    expect(drawer.dock.el.style.height).toBe("400px"); // 主区 800 的一半
    ptr("pointermove", 700);
    expect(drawer.dock.el.style.height).toBe("120px");
    ptr("pointerup", 700);
    expect(JSON.parse(localStorage.getItem("cc-monitor.bottom-drawer") ?? "{}").height).toBe(120);
    edge.dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    expect(drawer.dock.el.style.height).toBe("240px");
    edge.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowUp", bubbles: true }));
    expect(drawer.dock.el.style.height).toBe("256px");
    rect.mockRestore();
    drawer.dock.close();
  });

  it("页签上 ← → 换页", () => {
    const { tasks, agents, drawer } = mountPanels();
    tasks.setSession("s", tasksOf([task("1")]));
    agents.setSession("s", runs([run("r1")], "核心·agent 1 · 1 在跑"));
    drawer.toggle("tasks");
    drawer.dock.el.querySelector("[role=tablist]")!.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true }));
    expect(open(drawer)).toBe("agents");
    drawer.dock.close();
  });

  it("任务表又来一份：同 id 的行原地改（不整表重建）", () => {
    const { tasks, drawer } = mountPanels();
    drawer.toggle("tasks");
    tasks.setSession("s", tasksOf([task("1"), task("2")]));
    const row1 = drawer.dock.el.querySelector('[data-task-id="1"]');
    tasks.setSession("s", tasksOf([{ ...task("1"), status: "completed", statusText: "乙态" }, task("2"), task("3")]));
    expect(drawer.dock.el.querySelector('[data-task-id="1"]')).toBe(row1);
    expect(row1?.className).toContain("status-completed");
    expect(drawer.dock.el.querySelectorAll(".tasks-item").length).toBe(3);
    drawer.dock.close();
  });
});

describe("tab 右键菜单躲窗口边：放不下就往上 / 往左翻，贴边内缩 8px", () => {
  let rect: ReturnType<typeof vi.spyOn>;
  beforeEach(() => {
    rect = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockReturnValue({
      x: 0,
      y: 0,
      left: 0,
      top: 0,
      right: 200,
      bottom: 300,
      width: 200,
      height: 300,
      toJSON: () => ({}),
    } as DOMRect);
  });
  afterEach(() => rect.mockRestore());

  const at = (x: number, y: number): [string, string] => {
    openMenu({ x, y }, [{ label: "一项", onClick: () => {} }]);
    const m = document.querySelector<HTMLElement>("body > [role=menu]")!;
    return [m.style.left, m.style.top];
  };

  it("放得下 ⇒ 就在光标处；靠下 ⇒ 往上翻；靠右 ⇒ 往左翻；两边都放不下 ⇒ 贴边内缩", () => {
    const [w, h] = [window.innerWidth, window.innerHeight];
    expect(at(100, 100)).toEqual(["100px", "100px"]);
    expect(at(100, h - 20)).toEqual(["100px", `${h - 20 - 300}px`]);
    expect(at(w - 20, 100)).toEqual([`${w - 20 - 200}px`, "100px"]);
    // 窗口比菜单还矮：翻上去会出顶 ⇒ 贴顶内缩 8px。
    const was = Object.getOwnPropertyDescriptor(window, "innerHeight");
    Object.defineProperty(window, "innerHeight", { value: 250, configurable: true });
    try {
      expect(at(100, 200)[1]).toBe("8px");
    } finally {
      if (was) Object.defineProperty(window, "innerHeight", was);
    }
  });
});

describe("会话头「⋯」＝ 右键菜单 ＋ 流的两个开关（过程默认展开 · 显示系统注入），每扇窗一份", () => {
  it("★ 两个开关在菜单末尾；点「显示系统注入」流根上的类跟着切、记住；点「过程默认展开」记住；Alt+↑↓ 没有轮时不出错", () => {
    localStorage.clear();
    const tm = makeTabs(["a", "b"]);
    const root = document.body.lastElementChild as HTMLElement;
    const anchor = document.createElement("button");
    document.body.appendChild(anchor);
    const item = (label: string): HTMLButtonElement | undefined =>
      [...document.querySelectorAll<HTMLButtonElement>("[role^=menuitem]")].find((b) => b.textContent?.includes(label));
    const injected = copyText("stream.injected.toggle");
    const proc = copyText("stream.proc.toggle");
    tm.openMenuFor(anchor, "a");
    expect([!!item(injected), !!item(proc)]).toEqual([true, true]);
    item(injected)!.click();
    expect(root.classList.contains("show-injected")).toBe(true);
    expect(localStorage.getItem("cc-monitor.stream.show-injected")).toBe("1");
    tm.openMenuFor(anchor, "a");
    expect(item(injected)!.getAttribute("aria-checked")).toBe("true");
    item(injected)!.click();
    expect(root.classList.contains("show-injected")).toBe(false);
    tm.openMenuFor(anchor, "a");
    item(proc)!.click();
    expect(localStorage.getItem("cc-monitor.stream.process-expanded")).toBe("1");
    tm.toggleProcessDefault();
    expect(localStorage.getItem("cc-monitor.stream.process-expanded")).toBe("0");
    expect(() => {
      tm.stepTurn(1);
      tm.stepTurn(-1);
    }).not.toThrow();
  });
});

describe("已结束的 tab 在右键菜单里关得掉（窄窗里那颗 × 看不见）", () => {
  it("已结束 ⇒ 菜单里有「关闭标签」，点了 tab 就没了；活着的没有这一项", () => {
    const tm = makeTabs(["a", "b"]);
    const st = inside(tm).store;
    (st.tabs.get("b") as Tab).face = goldenFace("ended");
    const menu = (tm as unknown as { menu: { open(e: MouseEvent, sid: string): void } }).menu;
    const items = (): HTMLButtonElement[] => [...document.querySelectorAll<HTMLButtonElement>("[role^=menuitem]")];
    const close = copyText("launch.slot.close");
    menu.open(new MouseEvent("contextmenu", { clientX: 1, clientY: 1 }), "a");
    expect(items().some((b) => b.textContent === close)).toBe(false);
    menu.open(new MouseEvent("contextmenu", { clientX: 1, clientY: 1 }), "b");
    const item = items().find((b) => b.textContent === close);
    expect(item, "已结束的 tab 菜单里没有关闭").toBeTruthy();
    item!.click();
    expect(st.tabs.has("b")).toBe(false);
  });
});

describe("说不清（那台暂时看不见）不当已结束：tab 上是另一个状态，只在右键菜单里关", () => {
  it("说不清的 tab 挂 `.unseen` 不挂 `.ended`；中键与 W 不关它，菜单里能关并说它会回来", () => {
    const tm = makeTabs(["u", "e"], "pi");
    const st = inside(tm).store;
    (st.tabs.get("u") as Tab).face = goldenFace("unseen");
    (st.tabs.get("e") as Tab).face = goldenFace("ended");
    tm.switchTo("e");
    tm.switchTo("u");
    const btn = (sid: string): HTMLElement =>
      (tm as unknown as { bar: { tabButtons: Map<string, { root: HTMLElement }> } }).bar.tabButtons.get(sid)!.root;
    expect([btn("u").hasAttribute("data-unseen"), btn("u").classList.contains("ended")]).toEqual([true, false]);
    expect([btn("e").hasAttribute("data-unseen"), btn("e").classList.contains("ended")]).toEqual([false, true]);
    // 中键：已结束的关、说不清的不关。
    btn("u").dispatchEvent(new MouseEvent("mousedown", { button: 1, bubbles: true, cancelable: true }));
    expect(st.tabs.has("u")).toBe(true);
    // W：当前是说不清的那个 ⇒ 不关。
    tm.closeActiveIfArchived();
    expect(st.tabs.has("u")).toBe(true);
    // 右键菜单里能关，第二行说连上那台之后会回来。
    const menu = (tm as unknown as { menu: { open(e: MouseEvent, sid: string): void } }).menu;
    menu.open(new MouseEvent("contextmenu", { clientX: 1, clientY: 1 }), "u");
    const item = [...document.querySelectorAll<HTMLButtonElement>("[role^=menuitem]")].find(
      (b) => b.querySelector("[data-part=label]")?.textContent === copyText("launch.slot.close"),
    )!;
    expect(item.disabled).toBe(false);
    expect(item.querySelector("[data-part=why]")?.textContent).toBe(copyText("tabMenu.close.unseen", { machine: "pi" }));
    item.click();
    expect(st.tabs.has("u")).toBe(false);
    btn("e").dispatchEvent(new MouseEvent("mousedown", { button: 1, bubbles: true, cancelable: true }));
    expect(st.tabs.has("e")).toBe(false);
  });
});

describe("栏顶「文件」的多机选单：本机算一台排第一；点外面收起；Esc 只关它", () => {
  afterEach(() => closeMenu());

  const press = (el: Element): void => {
    el.dispatchEvent(new PointerEvent("pointerdown", { bubbles: true, cancelable: true }));
  };

  it("本机 ＋ 两台 ⇒ 一个选单、本机在前；挑一台才开；点外面收起", async () => {
    const btn = document.createElement("button");
    document.body.appendChild(btn);
    files.opened = [];
    await openSftpFromTopbar(btn);
    const menus = document.querySelectorAll("[role=menu]");
    expect(menus).toHaveLength(1);
    const items = [...menus[0].querySelectorAll<HTMLElement>("[role=menuitem]")];
    expect(items.map((i) => i.textContent)).toEqual([machineName(LOCAL), "pi", "gpu"]);
    expect(files.opened, "挑之前不开").toEqual([]);
    press(document.body);
    expect(document.querySelectorAll("[role=menu]")).toHaveLength(0);
  });

  it("Esc 只关选单，不越过下面那层（多选 / 查找）", async () => {
    const below = floor();
    const btn = document.createElement("button");
    document.body.appendChild(btn);
    await openSftpFromTopbar(btn);
    esc();
    expect([document.querySelectorAll("[role=menu]").length, below.hits]).toEqual([0, 0]);
    esc();
    expect(below.hits).toBe(1);
    dispatcher.popOverlay(below);
  });
});

/** 别台的 tab：脸上带那台的名字（后端收下别台的会话那一下盖的那一枚）。 */
function farTabs(sid: string, origin: string, machine: string): TabManager {
  const tm = makeTabs([sid], origin);
  for (const t of tm.tabsInOrder()) t.face = { ...t.face!, machine };
  return tm;
}

describe("命令面板：远端会话的机器名只出一次", () => {
  it("会话行：机器名只在徽标那一格（标题里不再带一遍）", () => {
    const tm = farTabs("r", "pi", "pi");
    const [cmd] = sessionCommands(tm.tabsInOrder(), () => {}, () => undefined);
    expect(cmd.session?.machine).toBe("pi");
    expect(`${cmd.title} ${cmd.session?.title}`, cmd.title).not.toContain("pi");
  });

  it("徽标那一格只照脸上那一枚：脸不带 ⇒ 不出（来路是远端也不出）；挑会话那一格是来路", () => {
    const [far] = sessionCommands(farTabs("g", "gpu-01", "gpu-01").tabsInOrder(), () => {}, () => undefined);
    expect(far.session?.machine).toBe("gpu-01");
    expect(far.session?.origin, "挑会话那一格是来路").toBe("gpu-01");
    const [bare] = sessionCommands(makeTabs(["h"], "gpu-01").tabsInOrder(), () => {}, () => undefined);
    expect(bare.session?.machine, "脸上没那一枚 ⇒ 不按来路补").toBeNull();
  });
});

/** 一条只有工具调用的回复记录。 */
function toolCalls(calls: { id: string; name: string; input: unknown }[], cards: Record<string, string> = {}): LineRecord {
  return {
    agent: "claude",
    t: "reply",
    id: "a",
    at: "2026-01-01T02:02:00.000Z",
    atMs: Date.UTC(2026, 0, 1, 2, 2),
    blocks: calls.map((c) => ({ type: "tool_use", ...c })),
    autoReply: false,
    draw: "steps",
    human: false,
    cards,
  } as never;
}
function results(rs: { id: string; text: string; error?: boolean }[]): LineRecord {
  return {
    agent: "claude",
    t: "said",
    id: "u",
    at: "2026-01-01T02:03:00.000Z",
    atMs: Date.UTC(2026, 0, 1, 2, 3),
    blocks: rs.map((r) => ({ type: "tool_result", for: r.id, content: [{ type: "text", text: r.text }], isError: r.error ?? false })),
    who: { speaker: { kind: "toolResult" }, text: "" },
    draw: "steps",
    human: false,
  } as never;
}
const ctx = (): RenderContext => ({
  parentPath: "/p/s.jsonl",
  origin: LOCAL,
  toolUseNames: new Map(),
  toolUseElements: new Map(),
  pendingToolResults: new Map(),
});

describe("快捷键翻「自动跟随 / 自动切到前台」：说一句翻成了什么，并告诉设置窗", () => {
  it("翻一下 ⇒ 写盘、主窗口用上、右下角说「自动跟随：关」、发给设置窗翻完之后的两格", async () => {
    behavior.now = { autoFollowUserActive: true, bringMonitorToFrontOnUserActive: false, resumeCommandPresets: ["ccm"] } as never;
    behavior.saved = [];
    behavior.readFails = false;
    vi.mocked(emit).mockClear();
    const applied: unknown[] = [];
    await flipBehavior("autoFollowUserActive", (b) => applied.push(b.autoFollowUserActive));
    expect(behavior.saved, "只交翻的那一格（预设 · 另一个开关不跟着写回去）").toEqual([{ autoFollowUserActive: false }]);
    expect(applied).toEqual([false]);
    expect([...document.querySelectorAll("#kit-toast-stack > *")].map((t) => t.textContent ?? "").join("|")).toContain(
      copyText("behaviorToggle.autoFollow.off"),
    );
    expect(vi.mocked(emit).mock.calls).toEqual([
      ["behavior-toggled", { autoFollowUserActive: false, bringMonitorToFrontOnUserActive: false }],
    ]);
  });

  it("★ 读不成 ⇒ 一个字节不写、主窗口不改、不告诉设置窗，右下角说一句读不成（审计 03-B1）", async () => {
    behavior.now = { autoFollowUserActive: true, bringMonitorToFrontOnUserActive: false, resumeCommandPresets: ["ccm"] } as never;
    behavior.saved = [];
    behavior.readFails = true;
    vi.mocked(emit).mockClear();
    const applied: unknown[] = [];
    await flipBehavior("autoFollowUserActive", (b) => applied.push(b.autoFollowUserActive));
    behavior.readFails = false;
    expect(behavior.saved).toEqual([]);
    expect(applied).toEqual([]);
    expect(vi.mocked(emit).mock.calls).toEqual([]);
    const toasts = [...document.querySelectorAll("#kit-toast-stack > *")].map((t) => t.textContent ?? "").join("|");
    expect(toasts).toContain(copyText("behaviorToggle.flip.readFailed"));
  });

  it("翻转这一侧不认识设置窗：`behavior-toggle.ts` 不引 `settings/` 底下任何一份（设置窗要跟着变自己来引它）", () => {
    const code = readFileSync(resolve(REPO_ROOT, "src/frontend/ui/behavior-toggle.ts"), "utf8");
    const froms = [...code.matchAll(/from\s+"([^"]+)"/g)].map((m) => m[1]);
    expect(froms.length, "量具失效：一条 import 都没扫到").toBeGreaterThan(0);
    expect(froms.filter((f) => /(^|\/)settings\//.test(f))).toEqual([]);
  });
});

// 还没结果的那一步什么样子只照会话事实画（`pending[].state`）：在跑 · 在等你 · 状态不明；事实到之前不画状态（不当它在跑）；结果到了照结果。
describe("一步还没结果时：照会话事实画", () => {
  const icon = (row: HTMLElement) => row.querySelector(".step-icon")!.firstElementChild?.tagName.toLowerCase() ?? "";
  it("★ 刚建出来不画状态；事实说在跑 ⇒ 转圈；在等你批准 ⇒ 琥珀点「等你批准」＋ 已等多久；等的不是批准 ⇒「在等你」；状态不明 ⇒ 问号「状态不明」；结果到了照结果、之后的事实不改它", () => {
    const row = buildStepLine("Bash", { tool: "Bash", arg: "rm -rf build/", note: "清掉构建目录", known: true } as never, "t1");
    expect([row.dataset.state, row.dataset.call, icon(row)], "事实到之前不当它在跑").toEqual(["pending", "t1", ""]);
    paintWaiting(row, { state: "running", text: null, whyText: null }, null, false);
    expect([row.dataset.state, row.querySelector(".step-icon [role=progressbar], .step-icon > span") !== null]).toEqual(["running", true]);
    paintWaiting(row, { state: "awaiting", text: null, whyText: null }, "2m", true);
    expect([row.dataset.state, row.querySelector(".step-await")?.textContent, row.querySelector(".step-right")?.textContent]).toEqual(["awaiting", copyText("beSession.needs.approve"), "2m"]);
    expect(row.querySelector(".step-icon .step-await-dot"), "琥珀点").not.toBeNull();
    paintWaiting(row, { state: "awaiting", text: null, whyText: null }, null, false);
    expect(row.querySelector(".step-await")?.textContent).toBe(copyText("beSession.needs.unknown"));
    // 状态不明：右侧与悬停照核心写好的那两句（`text` · `whyText`）原样；事实里没有这一步 ⇒ 状态不明（这一判在桌面）。
    paintWaiting(row, { state: "unclear", text: "U-text", whyText: "U-why" }, null, false);
    expect([row.dataset.state, row.querySelector(".step-await"), row.querySelector(".step-right")?.textContent, icon(row)]).toEqual(["unclear", null, "U-text", "svg"]);
    expect(row.querySelector<HTMLElement>(".step-right")?.title, "悬停照后端写的那一句").toBe("U-why");
    paintWaiting(row, null, null, false);
    expect([row.querySelector(".step-right")?.textContent, row.querySelector<HTMLElement>(".step-right")?.hasAttribute("title")]).toEqual([copyText("runs.state.unknown"), false]);
    settleStepLine(row, undefined, { ok: true } as never, false);
    expect([row.dataset.state, row.querySelector(".step-await")]).toEqual(["ok", null]);
    paintWaiting(row, { state: "running", text: null, whyText: null }, null, false);
    expect(row.dataset.state, "结果已经到了的那一行不改").toBe("ok");
  });

  it("★ 会话事实比那一步的卡先到：建卡时就照它画（事实里没有的那一步不画，等下一份事实）", () => {
    const c = { ...ctx(), needs: { kind: "approve", call: "t2", waited: fmtDur(65) }, stepWait: (id: string) => ({ t1: { state: "running", text: null, whyText: null }, t2: { state: "awaiting", text: null, whyText: null } } as Record<string, { state: "running" | "awaiting"; text: null; whyText: null }>)[id] };
    const use = { ...(toolCalls([{ id: "t1", name: "Bash", input: {} }, { id: "t2", name: "Bash", input: {} }, { id: "t3", name: "Bash", input: {} }]) as object) } as unknown as LineRecord;
    const r = renderMessage(use, c);
    if (r.kind !== "steps") throw new Error(r.kind);
    const st = [0, 1, 2].map((i) => r.units[i].querySelector<HTMLElement>(".step-line")!.dataset.state);
    expect(st).toEqual(["running", "awaiting", "pending"]);
    expect(r.units[1].querySelector(".step-right")?.textContent).toBe(fmtDur(65));
  });
});

// 过程里的一步一行：主参数 · 说明 · 结果一句都是后端给的；界面只排、按 id 配对，耗时交那一个读口（两条记录后端解好的 `atMs`）。
describe("一步一行：后端的 steps / results 排成一行", () => {
  it("★ 发出时不画状态（等会话事实）；结果到了 ⇒ 对勾 ＋ 右侧小字（改动 +N −M · 读了几行 · 否则耗时）；失败 ⇒ 叉 ＋「失败 · 耗时」", () => {
    const c = ctx();
    const use = {
      ...(toolCalls([
        { id: "t1", name: "Bash", input: {} },
        { id: "t2", name: "Edit", input: {} },
        { id: "t3", name: "Read", input: {} },
        { id: "t4", name: "Bash", input: {} },
      ]) as object),
      steps: {
        t1: { tool: "Bash", arg: "rg -n x src", note: "找调用点", known: true },
        t2: { tool: "Edit", arg: "/w/src/a.py", path: true, known: true },
        t3: { tool: "Read", arg: "/w/src/b.py", path: true, known: true },
        t4: { tool: "Bash", arg: "pytest -q", known: true },
      },
    } as unknown as LineRecord;
    const r = renderMessage(use, c);
    if (r.kind !== "steps") throw new Error(r.kind);
    const line = (i: number) => r.units[i].querySelector<HTMLElement>(".step-line")!;
    expect([line(0).dataset.state, line(0).querySelector(".step-arg")?.textContent, line(0).querySelector(".step-note")?.textContent]).toEqual(["pending", "rg -n x src", "找调用点"]);
    const res = {
      ...(results([
        { id: "t1", text: "…" },
        { id: "t2", text: "…" },
        { id: "t3", text: "…" },
        { id: "t4", text: "Exit code 1", error: true },
      ]) as object),
      // 右侧那一句是核心写的（`text`，用时也是核心配好写进去的）：这里照抄。
      results: { t1: { ok: true, lines: 3, text: "1m" }, t2: { ok: true, added: 38, removed: 6, text: "+38 −6" }, t3: { ok: true, lines: 212, text: "L212" }, t4: { ok: false, text: "F · 1m" } },
    } as unknown as LineRecord;
    renderMessage(res, c);
    expect([0, 1, 2, 3].map((i) => [line(i).dataset.state, line(i).querySelector(".step-right")?.textContent])).toEqual([
      ["ok", "1m"],
      ["ok", "+38 −6"],
      ["ok", "L212"],
      ["failed", "F · 1m"],
    ]);
  });

  it("★ 报错尾巴只照后端写好的 `error`：结果原文里写着「Exit code 1」、退出码也给了而尾巴没写 ⇒ 不出；写了 ⇒ 照摆", () => {
    const c = ctx();
    const use = toolCalls([
      { id: "e1", name: "Bash", input: {} },
      { id: "e2", name: "Bash", input: {} },
    ]) as unknown as LineRecord;
    const r = renderMessage(use, c);
    if (r.kind !== "steps") throw new Error(r.kind);
    const res = {
      ...(results([
        { id: "e1", text: "Exit code 1", error: true },
        { id: "e2", text: "Exit code 1", error: true },
      ]) as object),
      results: { e1: { ok: false, exitCode: 1 }, e2: { ok: false, exitCode: 2, error: "TAIL-2" } },
    } as unknown as LineRecord;
    renderMessage(res, c);
    const said = (i: number) => r.units[i].querySelector(".block-tool-result-inline summary")?.textContent ?? "";
    expect(said(0)).not.toMatch(/exit|1/);
    expect(said(1)).toMatch(/TAIL-2/);
  });

  it("认不出的工具 ⇒ 问号 ＋「未识别结果 · 原文」；人拒了 ⇒「未批准」；没有 steps ⇒ 工具名 ＋ 入参一句兜底", () => {
    // 右侧那一句都是核心写的：认不出的工具那一句（`step.text`）· 结果那一句（`text`，用时由核心配好写进去）。
    expect(stepRight({ tool: "mcp__x", known: false, text: "UNK" } as never, { ok: true, text: "" })).toBe("UNK");
    expect(stateOf({ tool: "mcp__x", known: false } as never, { ok: true, text: "" }, false)).toBe("unknown");
    expect(stateOf(undefined, { ok: false, rejected: true, text: "R" }, true)).toBe("rejected");
    expect(stepRight({ tool: "mcp__x", known: false, text: "UNK" } as never, { ok: false, rejected: true, text: "R" }), "没成的照结果那一句").toBe("R");
    // ★ 结果那一格只给 `text` ⇒ 右侧照 `text`；还没结果 ⇒ 不写（界面不再自己算两条记录之间的用时）。
    expect(stepRight(undefined, { ok: false, text: "F · 41s" })).toBe("F · 41s");
    expect(stepRight(undefined, { ok: true, text: "" })).toBe("");
    expect(stepRight(undefined, undefined)).toBe("");
    // ★ 一步用时只在后端配：这里不再有自己算用时的读口。
    expect(Object.keys(stepLineModule)).not.toContain("durBetween");
    expect(Object.keys(durationFormatModule)).not.toContain("spanNow");
    expect(middleEllipsis(`/${"a".repeat(100)}/file.py`, 40)).toMatch(/^\/a+…\/file\.py$/);
  });
});

// 不是人说的（事件条）：来源只看后端给的 speaker，正文是后端解析好的树 `speaker.doc`。
describe("事件条：agent 交回 / 来话 · 另一会话 · 后台通知并条 · 中断标记", () => {
  const userRec = (speaker: object, ts = "2026-01-01T14:02:00.000Z", draw = "card"): LineRecord =>
    ({ agent: "claude", t: "said", id: "s", at: ts, blocks: [{ type: "text", text: "x" }], who: { speaker, text: "" }, draw, human: false }) as never;
  const para = (...k: unknown[]) => ({ blocks: [{ t: "p", k }], segs: [] });

  it("★ 交回默认展开、正文照树排、带「打开窗口 ›」（点了发 ccm:reveal-run）；途中来话默认收起；标签按运行表查", async () => {
    const c = { ...ctx(), runLabelOf: (run: string) => (run === "a7" ? "审面板交互" : undefined) };
    const r = renderMessage(userRec({ kind: "agentMessage", from: "a7", handback: true, doc: para("甲乙丙", { t: "b", k: ["已查完"] }, " ", { t: "m", tex: "a+b", m: null }) }), c);
    if (r.kind !== "card") throw new Error(r.kind);
    const el = r.element as HTMLDetailsElement;
    expect([el.open, el.querySelector(".speaker-title")?.textContent, el.querySelector(".speaker-tag")?.textContent]).toEqual([true, "agent「审面板交互」", copyText("speaker.tag.handback")]);
    expect(el.querySelector(".speaker-body")?.textContent).toContain("甲乙丙已查完");
    expect(el.querySelector(".speaker-body strong")?.textContent, "照树排：加粗是树上的节点").toBe("已查完");
    expect(el.querySelector(".speaker-body [data-math=inline]")?.textContent, "公式照树排（这棵树没带画单 ⇒ 照原文）").toBe("a+b");
    document.body.appendChild(el);
    const got: unknown[] = [];
    document.addEventListener("ccm:reveal-run", (e) => got.push((e as CustomEvent).detail), { once: true });
    el.querySelector<HTMLButtonElement>(".speaker-link")!.click();
    expect(got).toEqual([{ run: "a7" }]);
    const m = renderMessage(userRec({ kind: "agentMessage", from: "b2", name: "改中转", handback: false, doc: para("戊") }), c);
    if (m.kind !== "card") throw new Error(m.kind);
    expect([(m.element as HTMLDetailsElement).open, m.element.querySelector(".speaker-title")?.textContent]).toEqual([false, "agent「改中转」"]);
    const i = renderMessage(userRec({ kind: "interrupt" }), c);
    if (i.kind !== "card") throw new Error(i.kind);
    expect(i.element.textContent).toMatch(copyPattern("speaker.interrupt.line", {}, { whole: true }));
    expect(renderMessage(userRec({ kind: "system" }, undefined, "none"), c).kind, "系统注入默认不露").toBe("skip");
  });

  /** 一张收场通知卡：那一行是后端写好的 `row`（夹具故意不像文案模板，界面若还在自己拼字就对不上）；卡上挂记录 id（同 `markCardId`）。 */
  const notice = (id: string, row: string, end?: string): HTMLDetailsElement => {
    const r = renderMessage(userRec({ kind: "taskNotification", taskId: `t-${id}`, status: "killed", end, row }), ctx());
    if (r.kind !== "card") throw new Error(r.kind);
    r.element.setAttribute("data-id", id);
    return r.element as HTMLDetailsElement;
  };

  it("★ 收场通知那一行照抄后端写好的 row；没有通知组时就是它自己一张", () => {
    const a = notice("n1", "行甲", "failed");
    expect(a.querySelector(".notice-head")?.textContent).toBe("行甲");
    expect(a.querySelectorAll(".notice-row").length).toBe(1);
    expect([a.dataset.single, a.dataset.failed]).toEqual(["true", "true"]);
  });

  it("★ 通知组照会话事实那一格摆：首条那张当组、组头就是 head、别的成员收进它的展开、hidden 的行收起；幂等；整组不露 ⇒ 整张收起；只露一条 ⇒ 那一行", () => {
    const root = document.createElement("div");
    const [a, b, c] = [notice("n1", "行甲"), notice("n2", "行乙", "failed"), notice("n3", "行丙")];
    const solo = notice("n4", "行丁");
    root.append(a, b, c, solo);
    const run = (hidden: string[], head: string | null, failed: boolean) => [{ id: "n1", members: ["n1", "n2", "n3"], hidden, head, failed }];
    applyNotices(root, run(["n2"], "组头那一句", false));
    applyNotices(root, run(["n2"], "组头那一句", false));
    expect([a.hidden, b.hidden, c.hidden, solo.hidden], "只露首条那一张；不在组里的照旧").toEqual([false, true, true, false]);
    expect(a.querySelector(".notice-head")?.textContent).toBe("组头那一句");
    expect([...a.querySelectorAll<HTMLElement>(".notice-row")].map((r) => [r.textContent, r.hidden])).toEqual([
      ["行甲", false],
      ["行乙", true],
      ["行丙", false],
    ]);
    expect([a.dataset.single, a.dataset.failed]).toEqual([undefined, "false"]);

    applyNotices(root, run(["n1", "n2", "n3"], null, false));
    expect(a.hidden, "整组都交回了 ⇒ 整张收起").toBe(true);

    applyNotices(root, run(["n2", "n3"], null, false));
    expect(a.hidden).toBe(false);
    expect(a.querySelector(".notice-head")?.textContent, "只露一条 ⇒ 就是那一行").toBe("行甲");
    expect(a.dataset.single).toBe("true");
  });

  it("界面不判收场通知：不拼那一行、不数、不认状态词", () => {
    const src = readFileSync(resolve(REPO_ROOT, "src/frontend/ui/features/sessions/record/cards/speaker-bar.ts"), "utf8");
    expect(src).not.toContain('copyText("speaker.notice');
    expect(src).not.toContain('"killed"');
    expect(src).not.toContain("sp.status");
  });
});
