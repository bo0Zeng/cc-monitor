/**
 * **Esc 只住层栈一处、一下只退一层**：组字归输入法 → 录制中取消录制 → 最上面那个收得着的（一层，或不属于任何一层的输入框，
 * 谁更晚进来谁在上面）→ 什么都不做。退了一层就停下：不往下传，元素自己的监听收不到。提示框不算一层，每一下 Esc 顺手藏。
 * 静态那一半：`src/frontend/ui` 里除层栈外不认 Esc 键。
 */
import { describe, it, expect, beforeEach, afterEach, vi } from "vitest";

import { KeybindingDispatcher, type OverlayHandle } from "../../../../src/frontend/ui/keybindings/registry";
import { productionTsFiles } from "../../../test-support/production-sources.ts";
import { stripComments } from "../../../test-support/strip-comments.ts";

// 提示框那一收换成探针（层栈每一下 Esc 先叫它）。
const hid = vi.hoisted(() => vi.fn());
vi.mock("../../../../src/frontend/ui/kit/tooltip", () => ({ hideTooltips: hid }));

let d: KeybindingDispatcher;
let box: HTMLTextAreaElement;
let stream: HTMLElement;
let left: number;

function esc(at: Element = document.activeElement ?? document.body, init: KeyboardEventInit = {}): KeyboardEvent {
  const e = new KeyboardEvent("keydown", { code: "Escape", key: "Escape", bubbles: true, cancelable: true, ...init });
  at.dispatchEvent(e);
  return e;
}

/** 一层：Esc 到它 ⇒ 记一笔、自己出栈（同各处 close 的做法）。 */
function layer(name: string, log: string[], extra: Partial<OverlayHandle> = {}): OverlayHandle {
  const h: OverlayHandle = {
    ...extra,
    handleEsc: () => {
      log.push(name);
      d.popOverlay(h);
    },
  };
  return h;
}

beforeEach(() => {
  document.body.innerHTML = `
    <main id="message-stream" tabindex="-1"><div class="stream" id="w-stream" tabindex="-1"></div>
      <div data-role="composer"><textarea id="w-composer"></textarea></div></main>
    <div id="w-form"><input id="w-form-input" type="text" /></div>`;
  box = document.getElementById("w-composer") as HTMLTextAreaElement;
  stream = document.getElementById("w-stream")!;
  for (const el of [box, document.getElementById("w-form-input")!]) el.getClientRects = () => [new DOMRect(0, 0, 10, 10)] as unknown as DOMRectList;
  d = new KeybindingDispatcher();
  d.applyOverrides({});
  d.start();
  left = 0;
  d.homeInput(box, () => {
    left++;
    stream.focus();
  });
});
afterEach(() => {
  d.stop();
});

describe("Esc · 一下只退一层", () => {
  it("🔴 焦点在框里、之后开了面板（跟着标签页走的那种）⇒ 一下 Esc 只收面板，框不失焦", () => {
    const log: string[] = [];
    box.focus();
    d.pushOverlay(layer("dock", log, { passes: "all" }));
    esc();
    expect(log).toEqual(["dock"]);
    expect(document.activeElement).toBe(box);
    expect(left).toBe(0);
  });

  it("🔴 没有层、焦点在框里 ⇒ 第一下回到消息流，第二下什么都不变", () => {
    box.focus();
    const first = esc();
    expect(left).toBe(1);
    expect(document.activeElement).toBe(stream);
    expect(first.defaultPrevented).toBe(true);
    const second = esc();
    expect(left).toBe(1);
    expect(document.activeElement).toBe(stream);
    expect(second.defaultPrevented).toBe(false);
  });

  it("🔴 面板开着、后点进框 ⇒ 先离开框，再一下才收面板（谁更晚进来谁先退）", () => {
    const log: string[] = [];
    d.pushOverlay(layer("dock", log, { passes: "all" }));
    box.focus();
    esc();
    expect(left).toBe(1);
    expect(log).toEqual([]);
    esc();
    expect(log).toEqual(["dock"]);
  });

  it("🔴 层收过的 Esc 不再到元素自己的监听（框上挂探针）", () => {
    const probe = vi.fn();
    box.addEventListener("keydown", probe);
    box.focus();
    d.pushOverlay(layer("dock", [], { passes: "all" }));
    esc();
    esc(); // 这一下是离开框，同样不往下传
    expect(probe).not.toHaveBeenCalled();
  });

  it("🔴 只在焦点在自己里头时收 Esc 的层（就地表单）：焦点不在里头 ⇒ 轮到下面那一层", () => {
    const log: string[] = [];
    d.pushOverlay(layer("panel", log));
    d.pushOverlay(layer("form", log, { passes: "all", within: document.getElementById("w-form")! }));
    stream.focus();
    esc();
    expect(log).toEqual(["panel"]);
    (document.getElementById("w-form-input") as HTMLInputElement).focus();
    esc();
    expect(log).toEqual(["panel", "form"]);
  });

  it("🔴 组字中的 Esc 归输入法；录制快捷键时 Esc 只取消录制", () => {
    const log: string[] = [];
    d.pushOverlay(layer("dock", log, { passes: "all" }));
    box.focus();
    esc(box, { isComposing: true });
    expect(log).toEqual([]);
    expect(left).toBe(0);
    const got: (string | null)[] = [];
    d.startRecording((c) => got.push(c));
    esc();
    expect(got).toEqual([null]);
    expect(log).toEqual([]);
  });

  it("🔴 每一下 Esc 都先藏提示框（提示框不算一层，藏了照样往下退）", () => {
    hid.mockClear();
    box.focus();
    esc();
    esc();
    expect(hid).toHaveBeenCalledTimes(2);
    expect(left).toBe(1);
  });

  it("🔴 overlay.close 改了键 ⇒ 新键照样退一层，Esc 不再退", () => {
    d.setOverride("overlay.close", "Ctrl+KeyQ");
    box.focus();
    esc();
    expect(left).toBe(0);
    box.dispatchEvent(new KeyboardEvent("keydown", { code: "KeyQ", key: "q", ctrlKey: true, bubbles: true, cancelable: true }));
    expect(left).toBe(1);
  });
});

describe("Esc · 就地的层所在那一块被重画掉", () => {
  it("🔴 层栈自己摘掉它，Esc 轮到下面那一层", () => {
    const log: string[] = [];
    d.pushOverlay(layer("panel", log));
    const form = document.getElementById("w-form")!;
    d.pushOverlay(layer("form", log, { passes: "all", within: form }));
    (document.getElementById("w-form-input") as HTMLInputElement).focus();
    form.remove();
    esc(document.body);
    expect(log).toEqual(["panel"]);
  });
});

describe("Esc · 只住层栈一处（静态）", () => {
  it("🔴 除层栈外没有一处按键处理认 Esc 键", () => {
    const hits: string[] = [];
    for (const { file, text } of productionTsFiles("src/frontend/ui")) {
      if (file === "src/frontend/ui/keybindings/registry.ts") continue;
      const code = stripComments(text, "ts");
      if (/\.(key|code)\s*[!=]==?\s*["']Escape["']/.test(code) || /case\s+["']Escape["']/.test(code)) hits.push(file);
    }
    expect(hits, "这几处自己认 Esc：改成开着时压一层（`dispatcher.pushOverlay`），Esc 只经层栈").toEqual([]);
  });
});
