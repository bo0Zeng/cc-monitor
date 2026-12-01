/**
 * 审计 03-B1：设置窗读 config.json 读不成时，外观 · 行为两格不按缺省画、不给改、一个字节不写，横幅照实说读不成；
 * 读成了拨一格只交那一格（不把预设 · 另一个开关一起写回去）。
 *
 * 重子分区都换成占位（这里只看外观 · 行为两格）；config.json 换成 `config-patch-fake`（读得成 / 读不成由单条测试摆）。
 */
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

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
    refresh = (): Promise<void> => Promise.resolve();
  },
}));
vi.mock("../../../../src/frontend/ui/features/machines/footprint/settings/data-section", () => ({
  DataSection: class {
    element = document.createElement("div");
    refresh = (): Promise<void> => Promise.resolve();
  },
}));
vi.mock("../../../../src/frontend/ui/settings/diagnostics-section", () => ({
  DiagnosticsSection: class {
    element = document.createElement("div");
    headButton = () => document.createElement("button");
  },
}));
vi.mock("../../../../src/frontend/ui/features/assets/settings/ext-section", () => ({
  ExtSection: class {
    element = document.createElement("div");
    loadNow(): void {}
  },
}));
vi.mock("../../../../src/frontend/ui/features/accounts/settings/accounts-section", () => ({
  AccountsSection: class {
    element = document.createElement("div");
  },
}));
vi.mock("../../../../src/frontend/ui/keybindings/editor", () => ({
  KeybindingsEditor: class {
    element = document.createElement("div");
  },
}));
vi.mock("../../../../src/frontend/ui/keybindings/registry", () => ({
  dispatcher: {
    pushOverlay: vi.fn(),
    popOverlay: vi.fn(),
    startRecording: vi.fn(),
    cancelRecording: vi.fn(),
    exportOverrides: vi.fn().mockReturnValue({}),
    applyOverrides: vi.fn(),
  },
}));
vi.mock("../../../../src/frontend/ui/theme", () => ({
  applyTheme: vi.fn(),
  applyThemeToken: vi.fn(),
  themeIn: () => ({}),
  saveTheme: vi.fn().mockResolvedValue(undefined),
}));
vi.mock("../../../../src/frontend/ui/paths", () => ({
  readClaudeDir: () => Promise.resolve(null),
  setClaudeDirOverride: vi.fn().mockResolvedValue(undefined),
}));
vi.mock("../../../../src/frontend/ui/behavior", async (orig) => ({
  ...(await orig<typeof import("../../../../src/frontend/ui/behavior")>()),
  setBehavior: vi.fn().mockResolvedValue(undefined),
}));
vi.mock("../../../../src/frontend/ui/config", async (orig) => (await import("../config-patch-fake")).mockedConfigModule(orig));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ emit: vi.fn(), listen: vi.fn(() => Promise.resolve(() => {})) }));
vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({ close: vi.fn() }),
}));

import { SettingsPanel } from "../../../../src/frontend/ui/settings/panel";
import { __setHostFactsForTests } from "../../../../src/frontend/ui/features/machines/settings/host-os";
import { setBehavior } from "../../../../src/frontend/ui/behavior";
import { saveTheme } from "../../../../src/frontend/ui/theme";
import { copyText } from "../../../../src/frontend/ui/copy-table";
import { factsOn } from "../../../test-support/host-facts";
import { fakeCfg } from "../config-patch-fake";

beforeEach(() => {
  __setHostFactsForTests(factsOn("windows"));
  document.body.textContent = "";
  fakeCfg.load.mockReset();
  vi.mocked(fakeCfg.patches).mockReset();
  vi.mocked(setBehavior).mockClear();
  vi.mocked(saveTheme).mockClear();
});
afterEach(() => __setHostFactsForTests(null));

const tick = async (): Promise<void> => {
  for (let i = 0; i < 3; i += 1) await new Promise((r) => setTimeout(r, 0));
};

/** 名字是 `label` 的那个开关的拇指。 */
const thumb = (label: string): HTMLButtonElement => {
  const l = [...document.querySelectorAll<HTMLLabelElement>(".settings-switch-row label")].find(
    (x) => x.querySelector("span")?.firstChild?.textContent === label,
  );
  expect(l, `找不到开关「${label}」—— 下面是空真`).toBeTruthy();
  return l!.querySelector<HTMLButtonElement>("[role=switch]")!;
};
const resetBtn = (): HTMLButtonElement => {
  const b = [...document.querySelectorAll<HTMLButtonElement>("button")].find((x) => x.textContent === copyText("settingsPanel.appearance.reset"));
  expect(b, "找不到外观「恢复默认」那颗").toBeTruthy();
  return b!;
};

describe("B1 设置窗读 config.json 读不成", () => {
  it("★ 读不成 ⇒ 两格保持禁用、横幅说读不成；拨开关 · 恢复默认都不写", async () => {
    fakeCfg.load.mockRejectedValue(new Error("读坏了-xyz"));
    const p = new SettingsPanel({ windowMode: true });
    await p.open();
    await tick();
    const auto = thumb(copyText("settingsPanel.behavior.autoFollow"));
    expect(auto.getAttribute("aria-disabled"), "读不成还放开了行为开关").toBe("true");
    expect(thumb(copyText("settingsPanel.behavior.autoFront")).getAttribute("aria-disabled")).toBe("true");
    expect(resetBtn().disabled, "读不成还能点外观「恢复默认」").toBe(true);
    const inputs = [...document.querySelectorAll<HTMLInputElement>(".settings-group input")].filter((i) => i.type === "color");
    expect(inputs.length, "量具失效：一个取色框都没找到").toBeGreaterThan(0);
    expect(inputs.every((i) => i.disabled), "读不成还放开了外观那几格").toBe(true);
    expect(document.querySelector(".settings-banner")?.textContent).toContain(copyText("settingsPanel.config.readFailed"));
    auto.click();
    resetBtn().click();
    await tick();
    expect(vi.mocked(setBehavior)).not.toHaveBeenCalled();
    expect(vi.mocked(saveTheme)).not.toHaveBeenCalled();
    expect(vi.mocked(fakeCfg.patches)).not.toHaveBeenCalled();
  });

  it("★ 关窗再开就重读：这一回读成了 ⇒ 两格放开、横幅那一句撤掉", async () => {
    fakeCfg.load.mockRejectedValueOnce(new Error("读坏了-xyz"));
    const p = new SettingsPanel({ windowMode: false });
    await p.open();
    await tick();
    p.close();
    fakeCfg.load.mockResolvedValue({});
    await p.open();
    await tick();
    expect(thumb(copyText("settingsPanel.behavior.autoFollow")).getAttribute("aria-disabled")).toBe("false");
    expect(resetBtn().disabled).toBe(false);
    expect(document.querySelector(".settings-banner")?.textContent ?? "").not.toContain(copyText("settingsPanel.config.readFailed"));
  });

  it("正控：读成了拨一格 ⇒ 只交那一格（预设 · 另一个开关不跟着写）", async () => {
    fakeCfg.load.mockResolvedValue({ autoFollowUserActive: false, bringMonitorToFrontOnUserActive: true, resumeCommandPresets: ["ccm"] });
    const p = new SettingsPanel({ windowMode: true });
    await p.open();
    await tick();
    thumb(copyText("settingsPanel.behavior.autoFollow")).click();
    await tick();
    expect(vi.mocked(setBehavior).mock.calls).toEqual([[{ autoFollowUserActive: true }]]);
  });
});
