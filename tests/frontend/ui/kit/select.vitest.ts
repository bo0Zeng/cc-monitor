/**
 * 下拉：框上画当前项（身份块 · 字 · 灰字）· 点开是弹出菜单（宽同框、当前项打勾、不可选的灰着说为什么）·
 * 焦点在框上 ↑↓ 直接换值不展开（跳过不可选）· 换值回调、`setValue` 不回调 · 在模态框里弹出的压过那个框。
 */
import { describe, it, expect, vi, beforeAll, afterEach } from "vitest";
import {
  select,
  type SelectOption,
} from "../../../../src/frontend/ui/kit/select";
import { closeMenu } from "../../../../src/frontend/ui/kit/menu";
import { dispatcher } from "../../../../src/frontend/ui/keybindings/registry";

const menu = (): HTMLElement | null =>
  document.querySelector<HTMLElement>('body > [role="menu"]');
const rows = (): HTMLButtonElement[] => [
  ...(menu()?.querySelectorAll<HTMLButtonElement>('[role^="menuitem"]') ?? []),
];
const badge = (t: string) => (): HTMLElement => {
  const b = document.createElement("i");
  b.className = "lead";
  b.textContent = t;
  return b;
};
const OPTS: SelectOption[] = [
  { value: "work", label: "work", note: "默认", lead: badge("W") },
  {
    value: "api",
    label: "api",
    enabled: false,
    why: "需登录",
    lead: badge("A"),
  },
  { value: "personal", label: "personal", lead: badge("P") },
];

beforeAll(() => {
  dispatcher.applyOverrides({});
  dispatcher.start();
});
afterEach(() => {
  closeMenu();
  document.body.replaceChildren();
});

describe("下拉", () => {
  it("★ 框上画当前项：身份块 · 字 · 灰字；点开 ⇒ 菜单宽同框、当前项打勾、不可选的灰着说为什么；点一项 ⇒ 换值、回调、菜单关", () => {
    const onChange = vi.fn();
    const h = select({ label: "账号", options: OPTS, value: "work", onChange });
    document.body.appendChild(h.el);
    expect([
      h.el.getAttribute("aria-label"),
      h.el.dataset.value,
      h.el.querySelector(".lead")?.textContent,
      h.el.textContent,
    ]).toEqual(["账号", "work", "W", "Wwork默认"]);
    h.el.click();
    expect(menu()).not.toBeNull();
    expect(rows().map((r) => r.getAttribute("aria-checked"))).toEqual([
      "true",
      "false",
      "false",
    ]);
    expect(rows()[1].disabled, "不可选的灰着").toBe(true);
    expect(rows()[1].textContent).toContain("需登录");
    rows()[2].click();
    expect([
      h.value(),
      h.el.dataset.value,
      h.el.querySelector(".lead")?.textContent,
      menu(),
    ]).toEqual(["personal", "personal", "P", null]);
    expect(onChange).toHaveBeenCalledWith("personal");
  });

  it("★ 焦点在框上 ↑↓ 直接换值不展开、跳过不可选、到头停住；Alt+↓ 展开", () => {
    const onChange = vi.fn();
    const h = select({ label: "账号", options: OPTS, value: "work", onChange });
    document.body.appendChild(h.el);
    const press = (key: string, altKey = false) =>
      h.el.dispatchEvent(
        new KeyboardEvent("keydown", { key, altKey, bubbles: true }),
      );
    press("ArrowDown");
    expect([h.value(), menu()]).toEqual(["personal", null]);
    press("ArrowDown");
    expect(h.value(), "到头停住").toBe("personal");
    press("ArrowUp");
    expect(h.value(), "跳过不可选").toBe("work");
    expect(onChange.mock.calls.map((c) => c[0])).toEqual(["personal", "work"]);
    press("ArrowDown", true);
    expect(menu()).not.toBeNull();
  });

  it("★ closedKeys: open ⇒ 合着时方向键 / Home / End 一个都不换值；↓ 只展开；开着选了才回调", () => {
    const onChange = vi.fn();
    const h = select({
      label: "去向",
      options: OPTS,
      value: "work",
      onChange,
      closedKeys: "open",
    });
    document.body.appendChild(h.el);
    const press = (key: string, mods: KeyboardEventInit = {}) =>
      h.el.dispatchEvent(
        new KeyboardEvent("keydown", { key, bubbles: true, ...mods }),
      );
    for (const k of [
      "ArrowUp",
      "ArrowLeft",
      "ArrowRight",
      "Home",
      "End",
      "PageDown",
    ])
      press(k);
    press("ArrowUp", { altKey: true });
    press("ArrowRight", { ctrlKey: true });
    expect([h.value(), menu(), onChange.mock.calls.length]).toEqual([
      "work",
      null,
      0,
    ]);
    press("ArrowDown");
    expect(menu(), "↓ 展开").not.toBeNull();
    expect([h.value(), onChange.mock.calls.length], "展开不换值").toEqual([
      "work",
      0,
    ]);
    rows()[2].click();
    expect(onChange.mock.calls.map((c) => c[0])).toEqual(["personal"]);
  });

  it("setValue / setOptions 不回调；换了选项、原值不在了 ⇒ 落到第一个能选的", () => {
    const onChange = vi.fn();
    const h = select({ label: "机器", options: OPTS, onChange });
    expect(h.value(), "没给值 ⇒ 第一个能选的").toBe("work");
    h.setValue("personal");
    h.setOptions([
      { value: "a", label: "a", enabled: false },
      { value: "b", label: "b" },
    ]);
    expect(h.value()).toBe("b");
    expect(onChange).not.toHaveBeenCalled();
    h.setDisabled(true);
    expect(h.el.disabled).toBe(true);
  });

  it("在模态框里弹出 ⇒ 菜单压过那个框（不被背板盖住）；框外弹出的照旧", () => {
    const modal = document.createElement("div");
    modal.setAttribute("aria-modal", "true");
    const inside = select({ label: "账号", options: OPTS });
    modal.appendChild(inside.el);
    document.body.appendChild(modal);
    inside.el.click();
    expect(menu()?.dataset.overModal).toBe("true");
    closeMenu();
    const outside = select({ label: "账号", options: OPTS });
    document.body.appendChild(outside.el);
    outside.el.click();
    expect(menu()?.dataset.overModal).toBeUndefined();
  });
});

describe("下拉 · 悬停小卡 · 多了出筛选框", () => {
  it("选项带 peek ⇒ 面板里那一项悬停出小卡；选项多过 filterOver ⇒ 面板顶上出筛选框，少于等于不出", async () => {
    const { select } = await import("../../../../src/frontend/ui/kit/select");
    const opts = (n: number) =>
      Array.from({ length: n }, (_, i) => ({
        value: `v${i}`,
        label: `规则 ${i}`,
        peek: () =>
          Object.assign(document.createElement("div"), {
            textContent: `卡 ${i}`,
          }),
      }));
    const few = select({
      label: "源",
      options: opts(3),
      filterOver: 3,
      filterLabel: "筛选它们",
    });
    document.body.appendChild(few.el);
    few.el.click();
    expect(document.querySelector("input[data-menu-filter]")).toBeNull();
    const item = document.querySelector<HTMLElement>(
      '[role="menu"] [role^="menuitem"]',
    )!;
    vi.useFakeTimers();
    item.dispatchEvent(new MouseEvent("mouseenter"));
    vi.advanceTimersByTime(300);
    expect(document.querySelector("[data-menu-peek]")!.textContent).toBe(
      "卡 0",
    );
    vi.useRealTimers();
    few.el.click();
    const many = select({
      label: "源",
      options: opts(4),
      filterOver: 3,
      filterLabel: "筛选它们",
    });
    document.body.appendChild(many.el);
    many.el.click();
    expect(
      document
        .querySelector("input[data-menu-filter]")!
        .getAttribute("aria-label"),
    ).toBe("筛选它们");
  });
});

describe("下拉 · 合着时的灰字", () => {
  it("给了 `shownNote` ⇒ 框上用它（`\"\"` ⇒ 不写）；面板里那一项照旧带 `note`", () => {
    const sel = select({
      label: "src",
      options: [{ value: "p", label: "parent", note: "a-very-long-parent-title · night", shownNote: "" }],
      value: "p",
      onChange: () => {},
    });
    document.body.appendChild(sel.el);
    expect(sel.el.textContent).toBe("parent");
    sel.el.click();
    expect(rows()[0]!.textContent).toContain("a-very-long-parent-title · night");
    closeMenu();
    sel.el.remove();
  });
});

describe("下拉 · 定宽 · 读屏名", () => {
  it("★ `fixed` ⇒ 行里定宽（不占满一行、不挤旁边的标签）；不给 ⇒ 不写宽", () => {
    const a = select({ label: "a", options: OPTS, fixed: true });
    const b = select({ label: "b", options: OPTS });
    expect([a.el.style.flexGrow, a.el.style.flexShrink, a.el.style.width === "", b.el.style.flex, b.el.style.width]).toEqual(["0", "0", false, "", ""]);
  });

  it("★ 弹出层的读屏名照框上那一句（读屏名在框上另挂的也一样）", () => {
    const a = select({ label: "账号", options: OPTS });
    const b = select({ options: OPTS });
    b.el.setAttribute("aria-label", "导航");
    document.body.append(a.el, b.el);
    const names = [a, b].map((h) => {
      h.el.click();
      const n = menu()?.getAttribute("aria-label");
      closeMenu();
      return n;
    });
    expect(names).toEqual(["账号", "导航"]);
  });
});
