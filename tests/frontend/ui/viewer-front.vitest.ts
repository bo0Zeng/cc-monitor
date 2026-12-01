/**
 * 查看窗顶栏「终端」拉窗那一路（`entry-viewer.ts` 的 `viewerFront`），与主窗口 tab 那一组（`tabs.vitest.ts`「↗ 只发壳一条命令」）同形：
 * - 本机会话与远端会话各发壳一条 `bring_terminal_to_front {origin, sid}`，别的一概不发（不问后端 · 不走通道）；
 * - 那一张的按钮筛掉这扇窗做不了的［在 cc-monitor 里打开］·［更新］·［重新连接］，其余照摆；
 * - 在飞时再点照发（不去重）；
 * - 分不清 ⇒ 候选列成菜单，挑了一个就带着它（`pick`）再发一次。
 * 驱动的是真入口（DOMContentLoaded 那一臂），只替掉宿主那几样（窗口 · 事件 · 命令 · 通道 · 读历史 · 查看器本体 · 底部条 · 菜单）。
 */
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { FrontWindow } from "../../../src/frontend/ui/generated/FrontWindow";

/** 读历史那一问交回的那一行（每条用例开窗前换）。 */
let row: { sessionId: string; origin: string } = { sessionId: "s-local", origin: "<local>" };
const asked: string[] = [];

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => Promise.resolve(null)) }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    setTitle: () => Promise.resolve(),
    minimize: () => Promise.resolve(),
    isFullscreen: () => Promise.resolve(false),
    setFullscreen: () => Promise.resolve(),
  }),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
  emit: () => Promise.resolve(),
}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: () => Promise.resolve() }));
vi.mock("../../../src/comms/inward/chan", () => ({
  chan: { subscribe: () => Promise.resolve({ want: () => {}, stop: () => {} }) },
}));
vi.mock("../../../src/frontend/ui/ipc/chan-caller", async (actual) => ({
  ...(await actual<typeof import("../../../src/frontend/ui/ipc/chan-caller")>()),
  budgetWithin: () => ({}),
  callTyped: vi.fn((_origin: string, cmd: string) => {
    asked.push(cmd);
    return Promise.resolve(cmd === "machine-read" ? { machines: {} } : {});
  }),
}));
vi.mock("../../../src/frontend/ui/theme", () => ({ loadTheme: () => Promise.resolve({}) }));
vi.mock("../../../src/frontend/ui/keybindings/store", () => ({ getKeybindings: () => Promise.resolve({}) }));
vi.mock("../../../src/frontend/ui/features/sessions/history/history-list-reads", () => ({
  fetchList: () =>
    Promise.resolve({
      rows: [
        {
          sessionId: row.sessionId,
          label: "支付回调验签",
          projectName: "orders",
          projectPath: "/w/orders",
          jsonlPath: `/w/${row.sessionId}.jsonl`,
          origin: row.origin,
          agent: "claudecode",
          can: { fork: false, accounts: false },
          face: { dot: "live", life: { is: "live" }, can: { front: { can: "yes" } } },
        },
      ],
    }),
}));
vi.mock("../../../src/frontend/ui/features/sessions/record/views/session-viewer", () => ({
  SessionViewer: class {
    element = document.createElement("div");
    toggleSide(): void {}
    openFind(): void {}
    showBanner(): void {}
    load(): Promise<void> {
      return Promise.resolve();
    }
  },
}));
vi.mock("../../../src/frontend/ui/kit/toast", async (actual) => ({
  ...(await actual<typeof import("../../../src/frontend/ui/kit/toast")>()),
  toast: vi.fn(() => () => {}),
  failToast: vi.fn(),
}));
vi.mock("../../../src/frontend/ui/kit/menu", async (actual) => ({
  ...(await actual<typeof import("../../../src/frontend/ui/kit/menu")>()),
  openMenu: vi.fn(),
}));

import { invoke } from "@tauri-apps/api/core";
import { toast, type ToastOptions } from "../../../src/frontend/ui/kit/toast";
import { openMenu, type MenuItem } from "../../../src/frontend/ui/kit/menu";
import { copyText } from "../../../src/frontend/ui/copy-table";

const mockInvoke = invoke as unknown as ReturnType<typeof vi.fn>;
const settle = async (): Promise<void> => {
  for (let i = 0; i < 20; i++) await new Promise((r) => setTimeout(r, 0));
};

/** 入口挂在 DOMContentLoaded 上的那一臂：开窗那一下直接调它（每条用例各开一次，不叠监听）。 */
let boot: (() => unknown) | null = null;

beforeAll(async () => {
  const add = window.addEventListener.bind(window);
  const spy = vi.spyOn(window, "addEventListener").mockImplementation((type: string, fn: EventListenerOrEventListenerObject, opts?: boolean | AddEventListenerOptions) => {
    if (type === "DOMContentLoaded" && typeof fn === "function") boot = () => fn(new Event("DOMContentLoaded"));
    else add(type, fn, opts);
  });
  await import("../../../src/frontend/ui/entry-viewer");
  spy.mockRestore();
  expect(boot, "入口没挂 DOMContentLoaded").not.toBeNull();
});

/** 开一扇查看窗（那一行照 `r`），回顶栏那颗「终端」。 */
async function openViewer(r: { sessionId: string; origin: string }): Promise<HTMLElement> {
  row = r;
  document.body.innerHTML = '<div id="app"><main id="message-stream"></main><div id="status-bar"></div></div>';
  window.history.replaceState(null, "", `/viewer.html?viewer=${r.sessionId}&origin=${encodeURIComponent(r.origin)}`);
  await boot!();
  await settle();
  const label = copyText("terminal.head.front");
  const b = [...document.querySelectorAll<HTMLElement>(".viewer-topbar-acts button")].find((el) => el.getAttribute("aria-label") === label || el.title === label || el.textContent === label);
  expect(b, "顶栏没有「终端」那一颗").toBeDefined();
  return b!;
}

/** 壳那一条命令回什么。 */
function answer(front: () => Promise<unknown>): void {
  mockInvoke.mockImplementation((cmd: string) => (cmd === "bring_terminal_to_front" ? front() : Promise.resolve(null)));
}
const shellCalls = (): unknown[] => (mockInvoke.mock.calls as [string, unknown][]).filter(([c]) => c === "bring_terminal_to_front").map(([, a]) => a);
const face = (acts: unknown[]) => ({ title: "T-拉不过去", body: "B-正文", tone: "warn", acts });

beforeEach(() => {
  mockInvoke.mockReset();
  mockInvoke.mockImplementation(() => Promise.resolve(null));
  vi.mocked(toast).mockClear();
  vi.mocked(openMenu).mockClear();
  asked.length = 0;
});

describe("查看窗「终端」拉窗：只发壳一条命令", () => {
  it("★★ 本机会话与远端会话：各发壳一条 `bring_terminal_to_front {origin, sid}`，别的一概不发", async () => {
    for (const r of [
      { sessionId: "s-local", origin: "<local>" },
      { sessionId: "s-remote", origin: "devbox" },
    ]) {
      const b = await openViewer(r);
      answer(() => Promise.resolve({ kind: "switched" }));
      mockInvoke.mockClear();
      asked.length = 0;
      b.click();
      await settle();
      expect(shellCalls(), `${r.origin}`).toEqual([{ origin: r.origin, sid: r.sessionId }]);
      const others = (mockInvoke.mock.calls as [string, unknown][]).filter(([c]) => c !== "bring_terminal_to_front").map(([c]) => c);
      expect(others, `${r.origin}：点「终端」还发了别的命令`).toEqual([]);
      expect(asked, `${r.origin}：点「终端」还问了后端`).toEqual([]);
      expect(toast, "切过去了什么都不出").not.toHaveBeenCalled();
    }
  });

  it("★ 那一张的按钮去掉［在 cc-monitor 里打开］·［更新］·［重新连接］，其余照摆", async () => {
    const b = await openViewer({ sessionId: "s-remote", origin: "devbox" });
    answer(() => Promise.resolve({ kind: "said", ...face([{ kind: "open-here" }, { kind: "update" }, { kind: "reconnect" }, { kind: "retry" }, { kind: "connect" }, { kind: "open-in-terminal" }]) }));
    b.click();
    await settle();
    const opts = vi.mocked(toast).mock.calls.at(-1)?.[2] as ToastOptions | undefined;
    expect(opts, "没出那一条").toBeDefined();
    const acts = opts!.action === undefined ? [] : Array.isArray(opts!.action) ? opts!.action : [opts!.action];
    expect(acts.map((a) => a.label)).toEqual([copyText("front.act.retry"), copyText("front.act.connect"), copyText("mobDrawer.item.terminal")]);
  });

  it("★ 在飞时再点照发：不去重", async () => {
    const b = await openViewer({ sessionId: "s-local", origin: "<local>" });
    let release: (v: unknown) => void = () => {};
    answer(() => new Promise((r) => (release = r)));
    mockInvoke.mockClear();
    b.click();
    await settle();
    b.click();
    await settle();
    expect(shellCalls()).toEqual([
      { origin: "<local>", sid: "s-local" },
      { origin: "<local>", sid: "s-local" },
    ]);
    release({ kind: "switched" });
    await settle();
  });

  it("★ 分不清 ⇒ 候选列成菜单；挑了一个窗口就带着它（`pick`）再发一次", async () => {
    const b = await openViewer({ sessionId: "s-remote", origin: "devbox" });
    const w: FrontWindow = { title: "终端 2", program: "wezterm", hwnd: 42, pid: 7, start: "123" };
    answer(() => Promise.resolve({ kind: "pick", face: face([]), windows: [w] }));
    mockInvoke.mockClear();
    b.click();
    await settle();
    const items = vi.mocked(openMenu).mock.calls.at(-1)?.[1] as MenuItem[] | undefined;
    const item = items?.find((i) => i.label === "终端 2");
    expect(item, "候选窗口没进菜单").toBeDefined();
    answer(() => Promise.resolve({ kind: "switched" }));
    item!.onClick!();
    await settle();
    expect(shellCalls()).toEqual([
      { origin: "devbox", sid: "s-remote" },
      { origin: "devbox", sid: "s-remote", pick: w },
    ]);
  });
});
