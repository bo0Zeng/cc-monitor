/**
 * `src/frontend/ui/kit/native-menu.ts` 的判据：浏览器自带右键菜单只在界面这一处管。
 *
 * 落在可编辑的地方（文本类输入框 · 多行框 · contenteditable）⇒ 放行（剪切 · 复制 · 粘贴照用）；
 * 别处有选中的文字 ⇒ 拦下自带那一份、出 app 自己的复制菜单（复制 · 全选）；其余一律拦（不露返回 · 刷新 · 打印）。
 * 界面自己有菜单的那几处自己 `preventDefault`，与这里不打架。
 */
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const clip = vi.hoisted(() => ({ writeClipboard: vi.fn((_text: string) => Promise.resolve()) }));
vi.mock("../../../../src/frontend/ui/clipboard", () => clip);
const toast = vi.hoisted(() => ({ failToast: vi.fn() }));
vi.mock("../../../../src/frontend/ui/kit/toast", async (orig) => ({ ...(await orig<object>()), failToast: toast.failToast }));

import { installNativeMenuGuard } from "../../../../src/frontend/ui/kit/native-menu";
import { closeMenu } from "../../../../src/frontend/ui/kit/menu";
import { copyText } from "../../../../src/frontend/ui/copy-table";
import { dispatcher } from "../../../../src/frontend/ui/keybindings/registry";
import { WALL_CEILING_MS } from "../../../test-support/wall-ceiling";

/** 在 `el` 上右键：回浏览器自带那一份会不会出（`defaultPrevented` ⇒ 不出）。 */
function rightClick(el: Element, x = 0, y = 0): boolean {
  const e = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: x, clientY: y });
  el.dispatchEvent(e);
  return !e.defaultPrevented;
}

const menus = (): HTMLElement[] => [...document.querySelectorAll<HTMLElement>('body > [role="menu"]')];
const items = (): HTMLButtonElement[] => [...(menus()[0]?.querySelectorAll<HTMLButtonElement>(':scope > [role^="menuitem"]') ?? [])];
function item(label: string): HTMLButtonElement {
  const hit = items().find((b) => b.textContent === label);
  if (hit === undefined) throw new Error(`菜单里没有「${label}」`);
  return hit;
}

/** 选中 `el` 里的全部字。 */
function select(el: Element): void {
  const r = document.createRange();
  r.selectNodeContents(el);
  window.getSelection()!.addRange(r);
}

function put<K extends keyof HTMLElementTagNameMap>(tag: K, set: (el: HTMLElementTagNameMap[K]) => void = () => {}): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  set(el);
  document.body.appendChild(el);
  return el;
}

beforeAll(() => {
  dispatcher.applyOverrides({});
  dispatcher.start();
  installNativeMenuGuard(document);
});

afterEach(() => {
  closeMenu();
  clip.writeClipboard.mockClear();
  toast.failToast.mockClear();
  window.getSelection()?.removeAllRanges();
  document.body.replaceChildren();
});

describe("浏览器自带右键菜单", () => {
  it("★ 空白处 · 普通文字 · 按钮上右键 ⇒ 拦", () => {
    expect(rightClick(document.body)).toBe(false);
    expect(rightClick(put("div", (d) => (d.textContent = "一段字")))).toBe(false);
    expect(rightClick(put("button"))).toBe(false);
    expect(rightClick(put("input", (i) => (i.type = "checkbox")))).toBe(false);
  });

  it("★ 文本类输入框 · 多行框 · contenteditable 里右键 ⇒ 放行（剪切 · 复制 · 粘贴）", () => {
    expect(rightClick(put("input"))).toBe(true);
    expect(rightClick(put("input", (i) => (i.type = "search")))).toBe(true);
    expect(rightClick(put("textarea"))).toBe(true);
    const ed = put("div", (d) => d.setAttribute("contenteditable", "true"));
    const inner = document.createElement("span");
    ed.appendChild(inner);
    expect(rightClick(inner)).toBe(true);
  });

  it("★ 可编辑区里有选中的字 ⇒ 照放自带那一份（剪切 · 粘贴要用）", () => {
    const t = put("textarea", (x) => (x.value = "选中这一段"));
    t.select();
    expect(rightClick(t)).toBe(true);
    expect(menus()).toEqual([]);
  });

  it("★ 别处有选中的文字 ⇒ 拦下自带那一份（不露打印 · 复制链接），在点下的地方出 app 自己的两项：复制 · 全选", () => {
    const p = put("p", (x) => (x.textContent = "选中这一段"));
    select(p);
    expect(rightClick(p, 40, 50)).toBe(false);
    expect(menus()).toHaveLength(1);
    expect(items().map((b) => b.textContent)).toEqual([copyText("render.codeBlock.copy"), copyText("mobFiles.menu.selectAll")]);
  });

  it("★ 复制 ⇒ 写进剪贴板的是选中的那几个字；写不进 ⇒ 报「复制失败」", async () => {
    const p = put("p", (x) => (x.textContent = "前半 后半"));
    const r = document.createRange();
    r.setStart(p.firstChild!, 3);
    r.setEnd(p.firstChild!, 5);
    window.getSelection()!.addRange(r);
    rightClick(p);
    item(copyText("render.codeBlock.copy")).click();
    await Promise.resolve();
    expect(clip.writeClipboard).toHaveBeenCalledWith("后半");
    expect(menus()).toEqual([]);

    clip.writeClipboard.mockRejectedValueOnce(new Error("写不进"));
    rightClick(p);
    item(copyText("render.codeBlock.copy")).click();
    await vi.waitFor(() => expect(toast.failToast).toHaveBeenCalledWith(copyText("detail.act.failed"), expect.any(Error), { level: "error" }), { timeout: WALL_CEILING_MS });
  });

  it("★ 全选 ⇒ 选区换成选中那一段所在的、最近一层自己滚动的框里的全部（不是整页）", () => {
    put("p", (x) => (x.textContent = "框外的字"));
    const box = put("div", (d) => (d.style.overflowY = "auto"));
    const one = document.createElement("p");
    one.textContent = "第一段";
    const two = document.createElement("p");
    two.textContent = "第二段";
    box.append(one, two);
    select(one);
    rightClick(one);
    item(copyText("mobFiles.menu.selectAll")).click();
    expect(window.getSelection()!.toString()).toBe(box.textContent);
  });

  it("没有自己滚动的框 ⇒ 全选整页", () => {
    const p = put("p", (x) => (x.textContent = "一段"));
    put("p", (x) => (x.textContent = "另一段"));
    select(p);
    rightClick(p);
    item(copyText("mobFiles.menu.selectAll")).click();
    expect(window.getSelection()!.toString()).toBe(document.body.textContent);
  });

  it("界面自己接了的那一处照它（自己 preventDefault）", () => {
    const own = put("input");
    own.addEventListener("contextmenu", (e) => e.preventDefault());
    expect(rightClick(own)).toBe(false);
  });
});
