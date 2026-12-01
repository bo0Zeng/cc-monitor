/**
 * 机器那一枚照脸摆（`SessionFace.machine`，后端收下别台的会话那一下盖；本机的脸不带）：标签栏的机器标签 · 会话头的机器那一格 ·
 * 批量菜单一行怎么称呼一个 tab，都只看脸上那一格，不按来路（`origin`）分本机远端。夹具故意让来路与那一格对不上：
 * 来路是远端、脸不带 ⇒ 不摆；来路是本机、脸带 ⇒ 摆。
 * 线上类型的生成物这一树不重打：脸上那一格用手写的夹具加上去（`withMachine`）。
 */
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn().mockResolvedValue(null) }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openPath: vi.fn(), openUrl: vi.fn() }));
vi.mock("../../../src/frontend/ui/terminal-front", () => ({ terminalFrontAvailable: () => true }));
vi.mock("../../../src/frontend/ui/kit/toast", () => ({ toast: vi.fn(), failToast: vi.fn(), recentToasts: vi.fn(() => []) }));
vi.mock("../../../src/frontend/ui/status-messages", () => ({ showMessage: vi.fn() }));
vi.mock("../../../src/frontend/ui/kit/dialog", () => ({ confirmDialog: vi.fn(), askText: vi.fn() }));

import { TabBarView, type TabBarViewHost } from "../../../src/frontend/ui/features/sessions/tab-bar-view";
import { TabStore } from "../../../src/frontend/ui/features/sessions/tab-store";
import type { TabBarPrefs } from "../../../src/frontend/ui/features/sessions/tab-bar-prefs";
import type { Tab } from "../../../src/frontend/ui/features/sessions/tab-model";
import { SessionHead } from "../../../src/frontend/ui/features/sessions/session-head";
import { openBatchMenu, type TabBatchHost, type TabBatchRun } from "../../../src/frontend/ui/features/sessions/launch/tab-batch-menu";
import { noteMachine } from "../../../src/frontend/ui/ipc/chan-caller";
import { LOCAL, type Machine } from "../../../src/frontend/ui/ipc/origin";
import { appStore } from "../../../src/frontend/ui/app-store";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { goldenFace } from "../../test-support/session-faces";
import type { Row } from "../../../src/frontend/ui/features/sessions/tab-drop";

/** 替身组表的栏：还没读到 `bar` 那一形（开着的照开的先后、都在顶层）。 */
const flatRows = (store: TabStore): Row[] => store.orderedIds.map((sid) => ({ kind: "tab", sid, origin: store.tabs.get(sid)?.origin ?? "", gid: null, indent: 0 }));

/** 一张活着的脸，带或不带机器那一枚（生成物没重打之前的手写夹具）。 */
const withMachine = (machine: string | null) => {
  const f = goldenFace("live-working-plain");
  const face = { ...f, can: { ...f.can, end: { can: "yes" as const } } };
  return machine === null ? face : { ...face, machine };
};

/** 两种对不上的：来路远端、脸不带 · 来路本机、脸带 "far"。 */
const CASES: readonly { sid: string; origin: Machine; machine: string | null }[] = [
  { sid: "r", origin: "devbox", machine: null },
  { sid: "l", origin: LOCAL, machine: "far" },
];

function tab(sid: string, origin: Machine, machine: string | null): Tab {
  return {
    sessionId: sid,
    title: `T-${sid}`,
    label: `T-${sid}`,
    projectDir: `/w/${sid}`,
    background: false,
    bgName: null,
    forkedFromSessionId: null,
    forkedLine: null,
    face: withMachine(machine),
    pinned: false,
    group: null,
    origin,
    cwd: "/w",
    writers: [],
    unreadSaid: null,
    autoAnswer: null,
    autoAnswerChoices: [],
    askEnd: null,
    backgroundWork: null,
    pending: [],
    lastSay: null,
  } as unknown as Tab;
}

beforeEach(() => {
  document.body.innerHTML = "";
  noteMachine(LOCAL, { name: "workstation", offlineSaid: "" });
  noteMachine("devbox", { name: "devbox", offlineSaid: "" });
});

describe("标签栏", () => {
  let bar: HTMLElement | null = null;
  afterEach(() => bar?.remove());

  it("★ 机器标签与 data-remote 只看脸上那一格", () => {
    const store = new TabStore();
    appStore.sessionAccount.set(new Map());
    for (const c of CASES) {
      store.tabs.set(c.sid, tab(c.sid, c.origin, c.machine));
      store.orderedIds.push(c.sid);
    }
    store.activeId = "r";
    const prefs = { collections: [], dissolveGroup: vi.fn(), renameGroup: vi.fn(), rows: () => flatRows(store) };
    const quiet = new Set(["isSelected", "takeSuppressedClick", "takeSuppressedHeadClick"]);
    const host = new Proxy({}, { get: (_t, k) => (quiet.has(String(k)) ? () => false : vi.fn()) }) as TabBarViewHost;
    bar = document.createElement("div");
    bar.id = "tab-bar";
    document.body.appendChild(bar);
    const view = new TabBarView(store, prefs as unknown as TabBarPrefs, bar, host);
    view.refresh();
    const root = (sid: string): HTMLElement => view.tabButtons.get(sid)!.root;
    expect(root("r").hasAttribute("data-remote"), "来路远端、脸不带 ⇒ 不算远端").toBe(false);
    expect(root("r").textContent).not.toContain("devbox");
    expect(root("l").hasAttribute("data-remote"), "来路本机、脸带 ⇒ 照脸").toBe(true);
    expect(root("l").textContent).toContain("far");
  });
});

describe("会话头", () => {
  const NO_SWITCHING = { active: () => null, facts: () => new Promise<never>(() => {}), send: vi.fn(), unavailable: () => null, reread: vi.fn(), toast: vi.fn() };
  const head = (t: Tab): HTMLElement => {
    const host = { active: () => t, openCwd: vi.fn(), front: vi.fn(), view: vi.fn(), find: vi.fn(), more: vi.fn(), resume: vi.fn(), reconnect: vi.fn(), planMark: () => null, menuItem: () => null, displayItems: () => [], tabOf: () => null, switchTo: vi.fn(), switching: NO_SWITCHING };
    const h = new SessionHead(host as never);
    document.body.appendChild(h.el);
    h.render(Date.parse("2026-10-05T12:00:00Z"));
    return h.el;
  };

  it("★ 机器那一格只看脸：脸带 ⇒ 写那个名字；不带 ⇒ 不写（来路的名字不出）", () => {
    expect(head(tab("r", "devbox", null)).textContent).not.toContain("devbox");
    document.body.innerHTML = "";
    const el = head(tab("l", LOCAL, "far"));
    expect(el.textContent).toContain("far");
    expect(el.textContent).not.toContain("workstation");
  });
});

describe("批量菜单", () => {
  it("★ 确认框里一行的称呼：脸带 ⇒ 名字写在括号里；不带 ⇒ 只写标题", async () => {
    const tabs = CASES.map((c) => tab(c.sid, c.origin, c.machine));
    const host = {
      tab: (sid: string) => tabs.find((t) => t.sessionId === sid),
      collectionsLoaded: () => true,
      collections: () => [],
      pinnedLoaded: () => true,
      landPinned: vi.fn(),
      joinGroup: vi.fn(),
      foundGroup: () => null,
      leaveGroup: vi.fn(),
      closeTabs: vi.fn(),
    } as unknown as TabBatchHost;
    const confirm = vi.fn(async (_spec: unknown) => false);
    const run = { stop: vi.fn(), start: vi.fn(), pin: vi.fn(), confirm } as unknown as TabBatchRun;
    openBatchMenu(new MouseEvent("contextmenu", { clientX: 1, clientY: 1 }), tabs.map((t) => t.sessionId), host, run);
    const label = copyText("tabBatch.menu.stop", { n: 2 });
    const item = [...document.body.querySelectorAll<HTMLElement>("[role^=menuitem]")].find((b) => b.querySelector("[data-part=label]")?.textContent === label);
    expect(item, "菜单里有结束那一项").toBeDefined();
    item!.click();
    await new Promise((r) => setTimeout(r, 0));
    const spec = confirm.mock.calls[0]?.[0] as { list: string[] };
    expect(spec.list).toEqual(["T-r", copyText("tabBatch.line.remote", { title: "T-l", machine: "far" })]);
  });
});
