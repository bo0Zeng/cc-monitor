/**
 * 快捷键编辑器跟着插件开关变：开着时书变成各台都不开某插件 ⇒ 它登的动作那几行从表里没了、开回来又在；
 * 关着时用户改过的键位仍在覆盖表里（开回来照旧）；录着键时书变了不打断录制。
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

const callTyped = vi.fn();
vi.mock("../../../../src/frontend/ui/ipc/chan-caller", () => ({ budgetWithin: () => 0, callTyped: (...a: unknown[]) => callTyped(...a) }));
vi.mock("../../../../src/frontend/ui/keybindings/store", () => ({ setKeybindings: () => Promise.resolve() }));
vi.mock("@tauri-apps/api/event", () => ({ emit: () => Promise.resolve() }));

import { KeybindingsEditor } from "../../../../src/frontend/ui/keybindings/editor";
import { dispatcher } from "../../../../src/frontend/ui/keybindings/registry";
import { __resetFeaturesForTests, refreshFeatures } from "../../../../src/frontend/ui/ui-feature";
import type { FeatureCell } from "../../../../src/frontend/ui/generated/machines/FeatureCell";

const core = (name: string): FeatureCell => ({ name, title: `夹具·${name}`, tier:"core", next: true, said: "夹具·内核", state: "on" });
const on = (name: string): FeatureCell => ({ name, title: `夹具·${name}`, tier:"optional", next: true, said: "夹具·开", state: "on" });
const off = (name: string): FeatureCell => ({ name, title: `夹具·${name}`, tier:"optional", next: false, said: "夹具·关", state: "off" });

/** 本机一台：plan 开 / 关。 */
const plan = (open: boolean): void => {
  callTyped.mockResolvedValue({ columns: [{ machine: "夹具·本机", cells: [core("sessions"), core("machines"), open ? on("plan") : off("plan")] }] });
};

const row = (id: string): HTMLElement | null => document.querySelector<HTMLElement>(`[data-action-id="${id}"]`);

beforeEach(() => {
  __resetFeaturesForTests();
  callTyped.mockReset();
  document.body.replaceChildren();
  dispatcher.applyOverrides({});
});

describe("快捷键编辑器 · 跟着插件开关", () => {
  it("★ 开着时各台都关了 plan ⇒ plan 的动作那一行没了；开回来又在；别的照列", async () => {
    plan(true);
    await refreshFeatures();
    new KeybindingsEditor();
    expect(row("app.toggle-plan")).not.toBeNull();
    plan(false);
    await refreshFeatures();
    expect(row("app.toggle-plan"), "关了的插件的动作还列着").toBeNull();
    expect(row("app.open-settings")).not.toBeNull();
    plan(true);
    await refreshFeatures();
    expect(row("app.toggle-plan")).not.toBeNull();
  });

  it("★ 关着时它改过的键位留在覆盖表里，开回来照旧", async () => {
    plan(true);
    await refreshFeatures();
    new KeybindingsEditor();
    dispatcher.setOverride("app.toggle-plan", "KeyQ");
    plan(false);
    await refreshFeatures();
    expect(dispatcher.exportOverrides()["app.toggle-plan"]).toBe("KeyQ");
    plan(true);
    await refreshFeatures();
    expect(row("app.toggle-plan")).not.toBeNull();
    expect(dispatcher.effectiveChord("app.toggle-plan")).toBe("KeyQ");
  });

  it("录着键时书变了 ⇒ 不重画（录的那一格还在页上）", async () => {
    plan(true);
    await refreshFeatures();
    new KeybindingsEditor();
    const rec = row("app.open-settings")!.querySelector<HTMLButtonElement>(".kb-editor-btn-record")!;
    rec.click();
    const cell = row("app.open-settings")!.querySelector(".kb-editor-chord")!;
    plan(false);
    await refreshFeatures();
    expect(cell.isConnected, "录着键时表身被换掉了").toBe(true);
    dispatcher.cancelRecording();
  });
});
