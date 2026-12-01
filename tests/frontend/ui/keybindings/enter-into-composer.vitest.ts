/**
 * **Enter 进框**（会话页空闲时）：焦点什么都不在 · 在消息流容器 · 在标签页的消息流本身 ⇒ 进框；焦点在按钮上 · 在框里 · 模态框开着 ⇒ 不进。
 */
import { describe, it, expect, beforeEach, afterEach } from "vitest";

import { KeybindingDispatcher } from "../../../../src/frontend/ui/keybindings/registry";

let d: KeybindingDispatcher;
let box: HTMLTextAreaElement;
let stream: HTMLElement;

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
  d.homeInput(box, () => stream.focus());
});
afterEach(() => {
  d.stop();
});

describe("Enter 进框（会话页空闲时）", () => {
  let entered: number;
  const enter = (at: Element = document.activeElement ?? document.body, init: KeyboardEventInit = {}): KeyboardEvent => {
    const e = new KeyboardEvent("keydown", { code: "Enter", key: "Enter", bubbles: true, cancelable: true, ...init });
    at.dispatchEvent(e);
    return e;
  };
  beforeEach(() => {
    entered = 0;
    d.bind("composer.focus", () => entered++);
    stream.insertAdjacentHTML("beforeend", `<button id="w-card-btn">展开</button>`);
  });

  it("🔴 焦点什么都不在 · 在消息流容器本身 · 在这个标签页的消息流本身 ⇒ 进框，那一下不落进别处", () => {
    (document.activeElement as HTMLElement | null)?.blur();
    const e = enter(document.body);
    document.getElementById("message-stream")!.focus();
    enter();
    stream.focus();
    enter();
    expect(entered).toBe(3);
    expect(e.defaultPrevented).toBe(true);
  });

  it("🔴 焦点在消息流里一颗按钮上 · 在框里 · 对话框开着 ⇒ 不进框（Enter 归它们自己）", () => {
    document.getElementById("w-card-btn")!.focus();
    enter();
    box.focus();
    enter();
    stream.focus();
    d.pushOverlay({ modal: true, handleEsc: () => {} });
    enter();
    expect(entered).toBe(0);
  });

  it("🔴 跟着标签页走、不挡单键的那几层开着（任务面板）⇒ 照样进框", () => {
    stream.focus();
    d.pushOverlay({ passes: "all", handleEsc: () => {} });
    enter();
    expect(entered).toBe(1);
  });
});
