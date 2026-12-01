// tab 栏多选：单击 · Ctrl 单击 · Shift 单击 · Esc 那一层 · 整刷时掉出不在的。
import { describe, it, expect, vi, afterEach } from "vitest";
import { TabSelection } from "../../../src/frontend/ui/features/sessions/tab-selection";
import { dispatcher } from "../../../src/frontend/ui/keybindings/registry";

const ORDER = ["a", "b", "c", "d", "e"];

afterEach(() => vi.restoreAllMocks());

describe("多选", () => {
  it("单击清掉多选；Ctrl 单击加 / 移，多选空时当前 tab 一并算进", () => {
    const sel = new TabSelection(() => {});
    sel.toggle("c", "a");
    expect(sel.inOrder(ORDER)).toEqual(["a", "c"]);
    sel.toggle("a", "a");
    expect(sel.inOrder(ORDER)).toEqual(["c"]);
    sel.plain("d");
    expect(sel.size).toBe(0);
  });

  it("Shift 单击照条上顺序从锚到它；锚不在条上 ⇒ 以当前 tab 为锚", () => {
    const sel = new TabSelection(() => {});
    sel.plain("b");
    sel.range("d", ORDER, "a");
    expect(sel.inOrder(ORDER)).toEqual(["b", "c", "d"]);
    sel.plain("zz");
    sel.range("b", ORDER, "e");
    expect(sel.inOrder(ORDER)).toEqual(["b", "c", "d", "e"]);
    sel.range("not-on-bar", ORDER, "a");
    expect(sel.size).toBe(0);
  });

  it("有选中 ⇔ Esc 那一层在栈上；Esc 清空、通知宿主一次、弹掉那一层", () => {
    const push = vi.spyOn(dispatcher, "pushOverlay");
    const pop = vi.spyOn(dispatcher, "popOverlay");
    const changed = vi.fn();
    const sel = new TabSelection(changed);
    sel.toggle("b", null);
    sel.toggle("c", null);
    expect(push).toHaveBeenCalledTimes(1);
    const layer = push.mock.calls[0]![0];
    layer.handleEsc!();
    expect(sel.size).toBe(0);
    expect(changed).toHaveBeenCalledTimes(1);
    expect(pop).toHaveBeenCalledTimes(1);
    expect(pop.mock.calls[0]![0]).toBe(layer);
  });

  it("整刷：不在了的掉出去（锚点同理），不通知宿主；掉空了弹掉那一层", () => {
    const pop = vi.spyOn(dispatcher, "popOverlay");
    const changed = vi.fn();
    const sel = new TabSelection(changed);
    sel.toggle("b", null);
    sel.toggle("c", null);
    sel.retain((sid) => sid !== "c");
    expect(sel.inOrder(ORDER)).toEqual(["b"]);
    sel.retain(() => false);
    expect(sel.size).toBe(0);
    expect(pop).toHaveBeenCalledTimes(1);
    expect(changed).not.toHaveBeenCalled();
    sel.range("d", ORDER, "a");
    expect(sel.inOrder(ORDER), "锚点也掉了 ⇒ 以当前 tab 为锚").toEqual(["a", "b", "c", "d"]);
  });
});
