/**
 * 外观页那两款字体下拉（界面字体 · 等宽字体）：是 kit 的下拉（按钮 ＋ 弹出菜单，读屏名是那一格的标签）；
 * 点一项 ⇒ 那一格当场生效（`--font-*` 变量）并落盘（`saveTheme` 收到那一款）；悬停一项 ⇒ 小卡用那一款字体写它的名字，
 * 「默认」那一项不出小卡。
 */
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

const { saved } = vi.hoisted(() => ({ saved: [] as Record<string, unknown>[] }));

vi.mock("../../../../src/frontend/ui/theme", async (orig) => ({
  ...(await orig<typeof import("../../../../src/frontend/ui/theme")>()),
  saveTheme: async (t: Record<string, unknown>) => {
    saved.push({ ...t });
  },
}));
vi.mock("../../../../src/frontend/ui/ipc/commands", () => ({
  commands: new Proxy({}, { get: () => () => Promise.reject(new Error("没有真后端")) }),
  openFileDialog: vi.fn(),
}));
vi.mock("../../../../src/frontend/ui/features/machines/settings/remote-section", () => ({
  MACHINE_PAGE_PREFIX: "machine:",
  LOCAL_MACHINE_PAGE_ID: "machine:<local>",
  RemoteSection: class {
    headActions = (): HTMLElement[] => [];
    pageIdOfMachine = (): string | null => null;
    menuFor = (): unknown[] => [];
    metaOfPage = (): string | null => null;
    setMachine = (): void => {};
    originOfPage = (): string | null => null;
    isUnconfiguredPage = (): boolean => false;
    element = document.createElement("div");
    refresh = vi.fn().mockResolvedValue(undefined);
  },
}));
vi.mock("../../../../src/frontend/ui/features/accounts/settings/accounts-section", () => ({
  AccountsSection: class { element = document.createElement("div"); },
}));
vi.mock("../../../../src/frontend/ui/keybindings/editor", () => ({
  KeybindingsEditor: class { element = document.createElement("div"); },
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ emit: vi.fn() }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ close: vi.fn() }) }));

import { SettingsPanel } from "../../../../src/frontend/ui/settings/panel";
import { copyText } from "../../../../src/frontend/ui/copy-table";
import { closeMenu } from "../../../../src/frontend/ui/kit/menu";
import { __setHostFactsForTests } from "../../../../src/frontend/ui/features/machines/settings/host-os";
import { __resetMachineContextForTests } from "../../../../src/frontend/ui/machine-context";
import { factsOn } from "../../../test-support/host-facts";

const FIELDS = [
  { name: copyText("settingsPanel.field.fontBase"), key: "font-base", pick: "Inter" },
  { name: copyText("settingsPanel.field.fontMono"), key: "font-mono", pick: "JetBrains Mono" },
];

const items = (): HTMLElement[] => [...document.querySelectorAll<HTMLElement>('body > [role="menu"] [role^="menuitem"]')];

/** 面板自己挂进 body。 */
function fontBox(name: string): HTMLButtonElement {
  new SettingsPanel({ windowMode: true });
  const box = document.querySelector<HTMLButtonElement>(`button[aria-haspopup="listbox"][aria-label="${name}"]`);
  expect(box, `「${name}」不是 kit 的下拉`).not.toBeNull();
  return box!;
}

beforeEach(() => {
  saved.length = 0;
  document.body.replaceChildren();
  __resetMachineContextForTests();
  __setHostFactsForTests(factsOn("linux"));
});
afterEach(() => {
  closeMenu();
  vi.useRealTimers();
});

describe("外观 · 字体下拉", () => {
  it.each(FIELDS)("★ $name：kit 的下拉，头一项是默认；点一款 ⇒ 当场生效并落盘", async ({ name, key, pick }) => {
    const box = fontBox(name);
    box.click();
    const got = items().map((b) => b.textContent ?? "");
    expect(got[0]).toContain(copyText("settingsPanel.font.default"));
    const row = items().find((b) => b.textContent?.includes(pick));
    expect(row, `下拉里没有 ${pick}`).toBeDefined();
    row!.click();
    await Promise.resolve();
    expect(box.textContent).toContain(pick);
    expect(document.documentElement.style.getPropertyValue(`--${key}`)).toContain(pick);
    expect(saved.at(-1)?.[key]).toContain(pick);
  });

  it.each(FIELDS)("★ $name：悬停一款 ⇒ 小卡用那一款字体写它的名字；默认那一项不出小卡", ({ name, pick }) => {
    fontBox(name).click();
    vi.useFakeTimers();
    items()[0]!.dispatchEvent(new MouseEvent("mouseenter"));
    vi.advanceTimersByTime(300);
    expect(document.querySelector("[data-menu-peek]"), "默认那一项不该出小卡").toBeNull();
    const row = items().find((b) => b.textContent?.includes(pick))!;
    row.dispatchEvent(new MouseEvent("mouseenter"));
    vi.advanceTimersByTime(300);
    const card = document.querySelector<HTMLElement>("[data-menu-peek]");
    const sample = card?.querySelector<HTMLElement>("span") ?? card;
    expect(sample?.textContent).toBe(pick);
    expect(sample?.style.fontFamily).toContain(pick);
  });
});
