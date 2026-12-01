/**
 * N22：快捷键单条「恢复默认」走同一条撞键确认（默认键已被别的动作占着 ⇒ 先问）；「已改 N 项」随每次改动实时更新（不等关编辑器）。
 */
import { describe, expect, it, vi, beforeEach } from "vitest";

const confirms: Array<{ title: string }> = [];
let answer = true;
vi.mock("../../../../src/frontend/ui/kit/dialog", () => ({
  confirmDialog: (o: { title: string }) => {
    confirms.push(o);
    return Promise.resolve(answer);
  },
}));
// 存取口：`setKeybindings` 记下每次交的那几条；`readKeybindings`（编辑器打开时重读）照 `kb.read` 回或抛。
const kb = vi.hoisted(() => ({
  sent: [] as Array<Record<string, string | null | undefined>>,
  read: (): Promise<Record<string, string | null>> => Promise.resolve({}),
}));
vi.mock("../../../../src/frontend/ui/keybindings/store", () => ({
  setKeybindings: (v: Record<string, string | null | undefined>) => {
    kb.sent.push(v);
    return Promise.resolve();
  },
  readKeybindings: () => kb.read(),
}));
vi.mock("@tauri-apps/api/event", () => ({ emit: () => Promise.resolve() }));

import { KeybindingsEditor } from "../../../../src/frontend/ui/keybindings/editor";
import { dispatcher } from "../../../../src/frontend/ui/keybindings/registry";

const flush = async (): Promise<void> => {
  for (let i = 0; i < 8; i += 1) await Promise.resolve();
};

function resetBtnOf(id: string): HTMLButtonElement {
  return document.querySelector<HTMLButtonElement>(`[data-action-id="${id}"] .kb-editor-btn-reset`)!;
}

describe("快捷键编辑器 · 单条恢复默认", () => {
  beforeEach(() => {
    confirms.length = 0;
    answer = true;
    document.body.replaceChildren();
    dispatcher.applyOverrides({});
  });

  it("★ 默认键被别的动作占着 ⇒ 先问；答否 ⇒ 两条都不动；答是 ⇒ 占着的那条解绑、这条回默认", async () => {
    let changes = 0;
    new KeybindingsEditor({ onChange: () => (changes += 1) });
    // tab.next 默认 BracketRight；把它让给 tab.prev，tab.next 改成别的。
    dispatcher.setOverride("tab.next", "KeyQ");
    dispatcher.setOverride("tab.prev", "BracketRight");
    answer = false;
    resetBtnOf("tab.next").click();
    await flush();
    expect(confirms.length).toBe(1);
    expect(dispatcher.effectiveChord("tab.next")).toBe("KeyQ");
    expect(dispatcher.effectiveChord("tab.prev")).toBe("BracketRight");
    answer = true;
    resetBtnOf("tab.next").click();
    await flush();
    expect(confirms.length).toBe(2);
    expect(dispatcher.effectiveChord("tab.next")).toBe("BracketRight");
    expect(dispatcher.effectiveChord("tab.prev")).toBeNull();
    expect(changes, "答是那一下改了键 ⇒ 报一次变更").toBe(1);
  });

  it("★ 同一个键在作用范围不相交的动作上不算撞（Alt+↑：主区上一轮 · 栏里往上挪）⇒ 不问，两条都留着", async () => {
    new KeybindingsEditor({ onChange: () => {} });
    dispatcher.setOverride("tabBar.move-up", "KeyQ");
    resetBtnOf("tabBar.move-up").click();
    await flush();
    expect(confirms.length).toBe(0);
    expect(dispatcher.effectiveChord("tabBar.move-up")).toBe("Alt+ArrowUp");
    expect(dispatcher.effectiveChord("session.prev-turn")).toBe("Alt+ArrowUp");
  });

  it("★ 默认键没人占 ⇒ 不问，直接回默认；每次改动都通知外面重数「已改 N 项」", async () => {
    let changes = 0;
    new KeybindingsEditor({ onChange: () => (changes += 1) });
    dispatcher.setOverride("tab.next", "KeyQ");
    resetBtnOf("tab.next").click();
    await flush();
    expect(confirms.length).toBe(0);
    expect(dispatcher.effectiveChord("tab.next")).toBe("BracketRight");
    expect(changes).toBe(1);
  });
});

describe("快捷键编辑器 · 恢复默认那颗是纯图标按钮", () => {
  it("代码画的 reset 图标、不带字；读屏名与悬停同一句", async () => {
    const { copyText } = await import("../../../../src/frontend/ui/copy-table");
    document.body.replaceChildren();
    new KeybindingsEditor({ onChange: () => {} });
    const b = resetBtnOf("tab.next");
    expect(b.textContent).toBe("");
    expect(b.querySelector<SVGElement>("svg")?.dataset.icon).toBe("reset");
    expect([b.getAttribute("aria-label"), b.title]).toEqual([copyText("rot.cell.reset"), copyText("rot.cell.reset")]);
  });
});

// 审计 03-B1：每次只交这一下前后变了的那几个 id（不整表写回，盘上别的 id 留着）；打开时重读，读不成就不给改、不写。
describe("快捷键编辑器 · 只交改到的那几条 · 读不成不给改", () => {
  const entries = (v: Record<string, unknown>): Array<[string, unknown]> => Object.entries(v).sort(([a], [b]) => (a < b ? -1 : 1));
  beforeEach(() => {
    confirms.length = 0;
    answer = true;
    kb.sent.length = 0;
    kb.read = () => Promise.resolve({});
    document.body.replaceChildren();
    dispatcher.applyOverrides({});
  });

  it("★ 单条回默认 ⇒ 只交那一个 id（undefined ＝ 删那一条）；别的覆盖不跟着交", async () => {
    new KeybindingsEditor({ onChange: () => {} });
    dispatcher.setOverride("tab.next", "KeyQ");
    dispatcher.setOverride("session.to-bottom", "KeyZ");
    resetBtnOf("tab.next").click();
    await flush();
    expect(kb.sent.map(entries)).toEqual([[["tab.next", undefined]]]);
  });

  it("★ 撞键确认了 ⇒ 交这一条 ＋ 被让出键的那一条，不多不少", async () => {
    new KeybindingsEditor({ onChange: () => {} });
    dispatcher.setOverride("tab.next", "KeyQ");
    dispatcher.setOverride("tab.prev", "BracketRight");
    dispatcher.setOverride("session.to-bottom", "KeyZ");
    resetBtnOf("tab.next").click();
    await flush();
    expect(kb.sent.map(entries)).toEqual([[["tab.next", undefined], ["tab.prev", null]]]);
  });

  it("★ 打开时读不成 ⇒ 各键与「全部重置」禁用、提示行说读不成；点了也不写", async () => {
    const { copyText } = await import("../../../../src/frontend/ui/copy-table");
    kb.read = () => Promise.reject(new Error("读坏了-xyz"));
    const ed = new KeybindingsEditor({ onChange: () => {} });
    dispatcher.setOverride("tab.next", "KeyQ");
    ed.open();
    await flush();
    expect(resetBtnOf("tab.next").disabled).toBe(true);
    expect(document.querySelector<HTMLButtonElement>(`[data-action-id="tab.next"] .kb-editor-btn-record`)!.disabled).toBe(true);
    expect(document.querySelector<HTMLButtonElement>(".kb-editor-reset-all")!.disabled).toBe(true);
    expect(document.querySelector(".kb-editor-overlay")?.textContent).toContain(copyText("keybindingEditor.reload.readFailed"));
    resetBtnOf("tab.next").click();
    await flush();
    expect(kb.sent).toEqual([]);
    expect(dispatcher.effectiveChord("tab.next"), "读不成时不该动生效的那份").toBe("KeyQ");
    ed.close();
  });

  it("正控：打开时读成了 ⇒ 照盘上那份摆、能改", async () => {
    kb.read = () => Promise.resolve({ "tab.next": "KeyZ" });
    const ed = new KeybindingsEditor({ onChange: () => {} });
    ed.open();
    await flush();
    expect(dispatcher.effectiveChord("tab.next")).toBe("KeyZ");
    expect(resetBtnOf("tab.next").disabled).toBe(false);
    expect(document.querySelector<HTMLButtonElement>(".kb-editor-reset-all")!.disabled).toBe(false);
    ed.close();
  });
});
