/**
 * 空闲时 Enter 进哪个框（`composer.focus` 那一下）接给谁：起真入口（`main.ts` · `entry-terminal.ts` 的 DOMContentLoaded），
 * 只替掉宿主那几样（窗口 · 事件 · 通道 · 主题 · 键位），问后端的一律挂着不回。
 *
 * - 主窗口：先会话输入框，它接了 ⇒ 终端页不动；它不接（占位标签页 · 框锁着）⇒ 抽屉里那一页终端页；
 * - 单独终端窗口：就是它那一页终端页。
 *
 * 两个框各自进不进（显着 · 锁着）见 `terminal-page.vitest.ts` 与 `keybindings/esc.vitest.ts`；这里只钉接线。
 */
import { afterEach, describe, expect, it, vi } from "vitest";

const never = (): Promise<never> => new Promise<never>(() => {});

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(() => never()), Channel: class {} }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    setTitle: () => Promise.resolve(),
    minimize: () => Promise.resolve(),
    isFullscreen: () => Promise.resolve(false),
    setFullscreen: () => Promise.resolve(),
    onFocusChanged: () => Promise.resolve(() => {}),
    onResized: () => Promise.resolve(() => {}),
    onCloseRequested: () => Promise.resolve(() => {}),
    listen: () => Promise.resolve(() => {}),
    label: "main",
  }),
}));
vi.mock("@tauri-apps/api/event", () => ({
  listen: () => Promise.resolve(() => {}),
  emit: () => Promise.resolve(),
}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: () => Promise.resolve() }));
vi.mock("../../../src/comms/inward/chan", () => ({
  chan: { subscribe: () => never(), call: () => never() },
}));
vi.mock("../../../src/frontend/ui/ipc/chan-caller", async (actual) => ({
  ...(await actual<typeof import("../../../src/frontend/ui/ipc/chan-caller")>()),
  callTyped: vi.fn(() => never()),
}));
vi.mock("../../../src/frontend/ui/theme", () => ({ loadTheme: () => Promise.resolve({}) }));
// 键位：主窗口挂着不回（绑键在读键位之前，之后那一串订会话流不用走）；单独终端窗口读回空覆盖（它读完键位才绑、才挂页）。
const keys = vi.hoisted(() => ({ answer: false }));
vi.mock("../../../src/frontend/ui/keybindings/store", () => ({ getKeybindings: () => (keys.answer ? Promise.resolve({}) : never()) }));

import { dispatcher } from "../../../src/frontend/ui/keybindings/registry";
import { Composer } from "../../../src/frontend/ui/features/sessions/record/composer";
import { TerminalPage } from "../../../src/frontend/ui/features/sessions/terminals/terminal-page";

/** 这一趟入口登记的「离开框」（`dispatcher.homeInput` 的第二个参数），照登记的先后。 */
let homes: (() => void)[] = [];

/** 起一遍入口：截下它挂的 DOMContentLoaded 与它绑的 `composer.focus`，跑完构造那一串，回那一下。 */
async function boot(load: () => Promise<unknown>): Promise<() => void> {
  const bound = new Map<string, () => void>();
  const bind = dispatcher.bind.bind(dispatcher);
  vi.spyOn(dispatcher, "bind").mockImplementation((id, cb) => {
    bound.set(id, cb);
    bind(id, cb);
  });
  homes = [];
  const home = dispatcher.homeInput.bind(dispatcher);
  vi.spyOn(dispatcher, "homeInput").mockImplementation((el, leave) => {
    homes.push(leave);
    home(el, leave);
  });
  let start: (() => Promise<void>) | null = null;
  const add = window.addEventListener.bind(window);
  vi.spyOn(window, "addEventListener").mockImplementation(((type: string, fn: EventListenerOrEventListenerObject, o?: boolean | AddEventListenerOptions) => {
    if (type === "DOMContentLoaded" && start === null && typeof fn === "function") start = fn as unknown as () => Promise<void>;
    else add(type, fn, o);
  }) as typeof window.addEventListener);
  await load();
  expect(start, "入口没挂 DOMContentLoaded").not.toBeNull();
  let failed: unknown = null;
  void start!().catch((e: unknown) => (failed = e));
  for (let i = 0; i < 50 && !bound.has("composer.focus") && failed === null; i++) await new Promise((r) => setTimeout(r, 0));
  expect(failed, "开页那一串抛了").toBeNull();
  const go = bound.get("composer.focus");
  expect(go, "入口没绑 composer.focus").toBeDefined();
  return go!;
}

afterEach(() => {
  vi.restoreAllMocks();
  dispatcher.stop();
});

describe("主窗口：空闲 Enter 先给会话输入框，接不了再给抽屉里的终端页", () => {
  it("🔴 会话输入框接了 ⇒ 终端页不动；接不了 ⇒ 抽屉里那一页终端页（不是「终端」视图那一页）", async () => {
    document.body.innerHTML = '<div id="app"><div id="tab-bar"></div><main id="message-stream"></main><div id="status-bar"></div></div>';
    const go = await boot(() => import("../../../src/frontend/ui/main"));
    const composer = vi.spyOn(Composer.prototype, "focus").mockReturnValue(true);
    const page = vi.spyOn(TerminalPage.prototype, "focus").mockReturnValue(true);
    go();
    expect(composer).toHaveBeenCalledTimes(1);
    expect(page).not.toHaveBeenCalled();

    composer.mockReturnValue(false);
    go();
    expect(composer).toHaveBeenCalledTimes(2);
    expect(page).toHaveBeenCalledTimes(1);
    const which = page.mock.contexts[0] as TerminalPage;
    expect(which.el.closest('[role="tabpanel"]'), "给的不是抽屉里那一页").not.toBeNull();
  });
});

describe("单独终端窗口：空闲 Enter 给它那一页终端页", () => {
  it("🔴 composer.focus ⇒ 窗里挂着的那一页的 focus()", async () => {
    keys.answer = true;
    history.replaceState(null, "", "/terminal.html?terminal=%251&name=w&title=w");
    document.body.innerHTML = '<div id="terminal-window"></div>';
    const go = await boot(() => import("../../../src/frontend/ui/entry-terminal"));
    // 入口绑完键再挂页：等它挂上。
    const root = document.getElementById("terminal-window")!;
    for (let i = 0; i < 50 && root.firstElementChild === null; i++) await new Promise((r) => setTimeout(r, 0));
    const page = vi.spyOn(TerminalPage.prototype, "focus").mockReturnValue(true);
    go();
    expect(page).toHaveBeenCalledTimes(1);
    const which = page.mock.contexts[0] as TerminalPage;
    expect(which.el.parentElement).toBe(root);

    // 框里 Esc（层栈叫那一页登记的「离开」）⇒ 焦点回空闲处：窗里没有消息流可回，什么都不在。
    expect(homes, "终端页的框没登记成不属于任何一层的输入框").toHaveLength(1);
    const held = document.createElement("input");
    document.body.appendChild(held);
    held.focus();
    homes[0]();
    expect(document.activeElement).toBe(document.body);
  });
});
