// 标签页的判据（vitest + jsdom，真 TabManager）：tab 多选与批量菜单 · 起新会话的占位标签页。
// 替身与夹具住 `tabs-rig-mocks.ts` · `tabs-rig.ts`（几份标签页判据共用）。

import { describe, it, expect, vi, beforeEach } from "vitest";

// 把重 / IPC 协作者换成空壳（替身住 `tabs-rig-mocks.ts`，几份标签页判据共用同一份）。
vi.mock("@tauri-apps/api/core", async () => (await import("./tabs-rig-mocks")).tauriCore());
vi.mock("@tauri-apps/plugin-opener", async () => (await import("./tabs-rig-mocks")).opener());
vi.mock("../../../src/frontend/ui/features/sessions/record/stream", async () => (await import("./tabs-rig-mocks")).stream());
vi.mock("../../../src/frontend/ui/features/sessions/record/record-timeline", async () => (await import("./tabs-rig-mocks")).recordTimeline());
vi.mock("../../../src/frontend/ui/features/sessions/record/branch-fold", async () => (await import("./tabs-rig-mocks")).branchFold());
vi.mock("../../../src/frontend/ui/features/sessions/record/render-stream-record", async () => (await import("./tabs-rig-mocks")).renderStreamRecord());
vi.mock("../../../src/frontend/ui/features/sessions/startup-perf", async () => (await import("./tabs-rig-mocks")).startupPerf());
vi.mock("../../../src/frontend/ui/features/sessions/record/cards", async () => (await import("./tabs-rig-mocks")).cards());
vi.mock("../../../src/frontend/ui/features/sessions/record/cards/subagent", async () => (await import("./tabs-rig-mocks")).subagent());
vi.mock("../../../src/frontend/ui/features/sessions/record/tasks-panel", async () => (await import("./tabs-rig-mocks")).tasksPanel());
vi.mock("../../../src/frontend/ui/kit/toast", async () => (await import("./tabs-rig-mocks")).toast());
vi.mock("../../../src/frontend/ui/features/sessions/launch/session-open", async (orig) => (await import("./tabs-rig-mocks")).sessionOpen(await orig<object>()));
vi.mock("../../../src/frontend/ui/features/sessions/launch/tab-batch-run", async (orig) => (await import("./tabs-rig-mocks")).tabBatchRun(await orig<object>()));
vi.mock("../../../src/frontend/ui/features/machines/backend-deploy", async () => (await import("./tabs-rig-mocks")).backendDeploy());
vi.mock("../../../src/frontend/ui/behavior", async () => (await import("./tabs-rig-mocks")).behavior());

import { TabManager } from "../../../src/frontend/ui/features/sessions/tabs";
import { goldenFace } from "../../test-support/session-faces";
import { closeMenu } from "../../../src/frontend/ui/kit/menu";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { dispatcher } from "../../../src/frontend/ui/keybindings/registry";
import { home, setGroups, makeTM } from "./tabs-rig";


describe("tab 多选与批量菜单", () => {
  let tm: TabManager;
  const btn = (sid: string): HTMLElement => home(tm).bar.tabButtons.get(sid)!.root;
  const click = (sid: string, mods: MouseEventInit = {}): void => {
    btn(sid).dispatchEvent(new MouseEvent("click", { bubbles: true, ...mods }));
  };
  /** 画出来带 `.selected` 的那几个（读 DOM，不读选中集合本身）。 */
  const drawnSelected = (): string[] =>
    home(tm).store.orderedIds.filter((sid) => btn(sid).classList.contains("selected")).sort();
  const rightClick = (sid: string): void => {
    btn(sid).dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, clientX: 5, clientY: 5 }));
  };
  const menuLabels = (): string[] =>
    [...(document.body.querySelector("[role=menu]")?.querySelectorAll("[role^=menuitem]") ?? [])].map(
      (b) => b.textContent ?? "",
    );
  beforeEach(() => {
    vi.clearAllMocks();
    document.body.querySelectorAll("[role=menu]").forEach((n) => n.remove());
    tm = makeTM();
    for (const sid of ["a", "b", "c", "d", "e"]) tm.ensureTab(sid, `/w/${sid}`, "p", LOCAL);
    // a、e 在组里 ⇒ 组员聚在第一个组员那一格：条上看得到的顺序是 a e（组）· b c d（散），不是到达的顺序。
    setGroups(tm, [{ id: "g", name: "组", tabs: ["a", "e"] }]);
    tm.switchTo("a");
    home(tm).bar.refresh();
  });

  it("S1 · Ctrl 加减（第一次把当前 tab 带上、不切 tab）· Shift 按条上的顺序连选 · 单击 / 空白 / Esc 清掉", () => {
    expect(home(tm).bar.visibleOrder(), "正控：组员聚在第一个组员那一格").toEqual(["a", "e", "b", "c", "d"]);
    click("b", { ctrlKey: true });
    expect(drawnSelected()).toEqual(["a", "b"]);
    expect(home(tm).store.activeId, "Ctrl 单击不切 tab").toBe("a");
    click("a", { ctrlKey: true });
    expect(drawnSelected()).toEqual(["b"]);
    click("a");
    expect(drawnSelected(), "单击清掉多选").toEqual([]);
    click("c", { shiftKey: true });
    // 锚点 a（上一次单击）到 c：条上是 a e b c —— 按到达顺序会是 a b c。
    expect(drawnSelected()).toEqual(["a", "b", "c", "e"]);
    click("e", { shiftKey: true });
    expect(drawnSelected(), "锚点不动，换一头（条上 a · e 相邻）").toEqual(["a", "e"]);
    const bar = document.body.firstElementChild as HTMLElement;
    // 空白 ＝ 列表里没有 tab 的地方（列表撑满栏顶那几条之下的整格）。
    (bar.querySelector(".tab-list") as HTMLElement).dispatchEvent(new MouseEvent("click", { bubbles: true }));
    expect(drawnSelected(), "点空白清掉").toEqual([]);
    click("b", { ctrlKey: true });
    closeMenu(); // 前面几条用例右键开过的菜单还压在弹层栈上（换了 DOM 不会自己出栈）
    dispatcher.applyOverrides({}); // 主窗口启动时那两下（键位表 ＋ 挂监听；Esc → 栈顶 overlay）
    dispatcher.start();
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true }));
    expect(drawnSelected(), "Esc 清掉").toEqual([]);
  });

  it("S2 · tab 没了自动掉出多选；右键没选中的 ⇒ 清掉多选、开单个菜单；右键选中的（≥2）⇒ 批量菜单带个数", () => {
    const head = (n: number): string => copyText("tabBatch.menu.head", { n });
    click("e", { ctrlKey: true });
    tm.onFace("e", goldenFace("ended"));
    tm.closeTab("e");
    expect(drawnSelected()).toEqual(["a"]);
    rightClick("a");
    const batchHead = (): string | null | undefined => document.body.querySelector("[role=menu] [role=presentation]")?.textContent;
    expect(batchHead(), "e 没了 ⇒ 多选只剩 a ⇒ 单个菜单").not.toBe(head(1));
    expect(batchHead()).not.toBe(head(2));
    click("b", { ctrlKey: true });
    rightClick("c");
    expect(drawnSelected(), "右键没选中的 ⇒ 清掉多选").toEqual([]);
    expect(batchHead(), "单个菜单").not.toBe(head(2));
    click("b", { ctrlKey: true });
    tm.onFace("b", goldenFace("ended"));
    for (const sid of ["a", "c"]) tm.onFace(sid, goldenFace("live-needs-you-tmux"));
    rightClick("b");
    const labels = menuLabels();
    expect(document.body.querySelector("[role=menu] [role=presentation]")?.textContent, "头一行「已选 N 个」").toBe(head(2));
    expect(labels).toContain(copyText("tabBatch.menu.stop", { n: 1 }));
    expect(labels).toContain(copyText("tabBatch.menu.startTmux", { n: 1 }));
    expect(labels).toContain(copyText("tabBatch.menu.close", { n: 1 }));
    expect(drawnSelected(), "开批量菜单不动多选").toEqual(["a", "b"]);
  });
});


describe("起新会话的占位标签页接在标签页栏里", () => {
  it("★ 恒在列表最末（后来的标签页 · 新建的组都排在它前面）；手动切到哪个标签页（连切回原来那个）⇒ 那一页收起；自动跟随不把人拽走", () => {
    const tm = makeTM();
    tm.createSkeletonTab("a", "/p/a", LOCAL, null);
    tm.createSkeletonTab("b", "/p/b", LOCAL, null);
    tm.switchTo("a");
    const shown: boolean[] = [];
    tm.onSlotShown = (on) => shown.push(on);
    tm.addLaunchSlot({ origin: "devbox", cwd: "/home/u/srv/billing", tmuxName: "billing-2", arrival: { by: { kind: "cwd", cwd: "/home/u/srv/billing" }, since: 0, session: null, host: null } });
    tm.createSkeletonTab("c", "/p/c", LOCAL, null);
    setGroups(tm, [{ id: "g1", name: "组一", tabs: ["b"] }]);
    tm.repaintTabBar();
    const list = home(tm).bar.listEl;
    const last = list.lastElementChild as HTMLElement;
    expect(last.querySelector("[data-slot]")?.textContent).toBe(`devbox/home/u/srv/billing${copyText("launch.placeholder.title")}`);
    expect(tm.debugSlots().showing).toBe(1);
    expect(shown).toEqual([true]);

    tm.switchTo("b", "auto");
    expect(tm.debugSlots().showing, "自动跟随不切").toBe(1);
    expect(tm.activeSessionId()).toBe("a");

    tm.switchTo("a");
    expect(tm.debugSlots().showing, "切回原来那个也收起").toBeNull();
    expect(tm.debugSlots().ids, "那一行留着、还在等").toEqual([1]);
    expect(shown).toEqual([true, false]);
  });

  it("★ 恢复一条已有标签页的会话（按 sid 认）⇒ 不长占位页，直接切到那个标签页、回「没接」；按目录认的新起照旧长", () => {
    const tm = makeTM();
    tm.createSkeletonTab("a", "/p/a", LOCAL, null);
    tm.createSkeletonTab("s1", "/p/s1", LOCAL, null);
    tm.switchTo("a");
    const taken = tm.addLaunchSlot({ origin: LOCAL, cwd: "/p", tmuxName: null, arrival: { by: { kind: "sid", sid: "s1" }, since: 0, session: null, host: null } });
    expect(taken, "已有标签页 ⇒ 不接").toBe(false);
    expect(tm.debugSlots().ids, "没长占位页").toEqual([]);
    expect(tm.activeSessionId(), "切到了那个标签页").toBe("s1");
    expect(tm.addLaunchSlot({ origin: LOCAL, cwd: "/p", tmuxName: null, arrival: { by: { kind: "sid", sid: "s9" }, since: 0, session: null, host: null } }), "没有那个标签页 ⇒ 照旧长").toBe(true);
    expect(tm.addLaunchSlot({ origin: LOCAL, cwd: "/p", tmuxName: null, arrival: { by: { kind: "cwd", cwd: "/p" }, since: 0, session: null, host: null } })).toBe(true);
    expect(tm.debugSlots().ids).toEqual([1, 2]);
  });

  it("★ 占位那一页显着 ⇒ 作用于当前会话的快捷键（查找 · 折叠 · 翻轮 · 到底 · 关 · 开目录 · 开窗 · 菜单 · 终端）不落到底下那个真标签页；全局的照常", () => {
    const tm = makeTM();
    tm.createSkeletonTab("a", "/p/a", LOCAL, null);
    tm.switchTo("a");
    const sessionKeys = ["session.find", "session.toggle-process", "session.prev-turn", "session.next-turn", "session.to-bottom", "tab.close-archived", "tab.open-cwd", "tab.pop-out", "tab.context-menu", "terminal.bring-front", "panel.toggle-terminal"] as const;
    expect(sessionKeys.filter((k) => tm.shadowedBySlot(k)), "没有占位页时都照常").toEqual([]);
    tm.addLaunchSlot({ origin: "devbox", cwd: "/w/x", tmuxName: null, arrival: { by: { kind: "cwd", cwd: "/w/x" }, since: 0, session: null, host: null } });
    expect(sessionKeys.filter((k) => !tm.shadowedBySlot(k))).toEqual([]);
    expect(tm.shadowedBySlot("app.open-command-bar"), "全局的照常").toBe(false);
    expect(tm.shadowedBySlot("asks.next")).toBe(false);
    tm.switchTo("a");
    expect(tm.shadowedBySlot("session.find"), "切回真标签页 ⇒ 照常").toBe(false);
  });
});
