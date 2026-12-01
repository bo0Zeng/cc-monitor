// 「一个 store，一个 router」的判据：唯一的 pub-sub 原语 `Slice`（同值不通知 · 退订后不再收 · 一个订阅者抛不挡别人）
// 与 tab 路由 `TabRouter`（没权限的切不动；有权限的放行；手动切了恰好通知宿主一次、自动切不通知也不上锁）。
import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";
import { Slice } from "../../../src/frontend/ui/app-store";
import { TabStore } from "../../../src/frontend/ui/features/sessions/tab-store";
import { TabRouter } from "../../../src/frontend/ui/features/sessions/tab-router";
import type { Tab } from "../../../src/frontend/ui/features/sessions/tab-model";

describe("Slice：唯一的 pub-sub 原语", () => {
  it("同值不通知；换值恰好通知一次、带新值", () => {
    const s = new Slice(1);
    const got: number[] = [];
    s.subscribe((v) => got.push(v));
    s.set(1);
    expect(got).toEqual([]);
    s.set(2);
    expect(got).toEqual([2]);
    expect(s.get()).toBe(2);
  });

  it("订阅那一刻不回放当前值", () => {
    const s = new Slice("a");
    const fn = vi.fn();
    s.subscribe(fn);
    expect(fn).not.toHaveBeenCalled();
  });

  it("退订之后不再收；别的订阅者照收", () => {
    const s = new Slice(0);
    const a = vi.fn();
    const b = vi.fn();
    const offA = s.subscribe(a);
    s.subscribe(b);
    s.set(1);
    offA();
    s.set(2);
    expect(a).toHaveBeenCalledTimes(1);
    expect(b).toHaveBeenCalledTimes(2);
  });

  it("自定的相等判断：判同的不通知", () => {
    const s = new Slice({ n: 1 }, (x, y) => x.n === y.n);
    const fn = vi.fn();
    s.subscribe(fn);
    s.set({ n: 1 });
    s.set({ n: 2 });
    expect(fn).toHaveBeenCalledTimes(1);
  });

  it("一个订阅者抛异常，排在它后面的照样收到", () => {
    const s = new Slice(0);
    const warn = vi.spyOn(console, "warn").mockImplementation(() => {});
    const after = vi.fn();
    s.subscribe(() => {
      throw new Error("坏了");
    });
    s.subscribe(after);
    s.set(1);
    expect(after).toHaveBeenCalledWith(1);
    warn.mockRestore();
  });
});

function tab(id: string, life: "live" | "ended"): Tab {
  return { sessionId: id, face: { life: { is: life } }, pending: [] } as unknown as Tab;
}

function storeWith(...tabs: Tab[]): TabStore {
  const store = new TabStore();
  for (const t of tabs) {
    store.tabs.set(t.sessionId, t);
    store.orderedIds.push(t.sessionId);
  }
  return store;
}

describe("TabRouter：谁有权切", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-01-01T00:00:00Z"));
  });
  afterEach(() => vi.useRealTimers());

  it("活着的、不是当前的 ⇒ 放行切过去；已经是当前的 ⇒ 只按设置拉前", () => {
    const store = storeWith(tab("a", "live"), tab("b", "live"));
    store.activeId = "a";
    const r = new TabRouter(store);
    expect(r.autoFollow("b")).toBe("switch");
    expect(r.autoFollow("a")).toBe("front-only");
  });

  it("没权限的切不动：重放批里 · 设置关了 · 没有这个 tab · 已结束", () => {
    const store = storeWith(tab("a", "live"), tab("b", "live"), tab("c", "ended"));
    store.activeId = "a";
    const r = new TabRouter(store);
    expect(r.autoFollow("zz")).toBe("ignore");
    expect(r.autoFollow("c")).toBe("ignore");
    store.inBatch = true;
    expect(r.autoFollow("b")).toBe("ignore");
    store.inBatch = false;
    r.applyBehavior({ autoFollowUserActive: false, bringMonitorToFrontOnUserActive: false } as Parameters<TabRouter["applyBehavior"]>[0]);
    expect(r.autoFollow("b")).toBe("ignore");
  });

  it("手动切了恰好通知宿主一次，5 秒内自动跟随切不动，过了 5 秒又放行", () => {
    const store = storeWith(tab("a", "live"), tab("b", "live"));
    store.activeId = "a";
    const r = new TabRouter(store);
    r.persistLastActive = false;
    const host = vi.fn();
    r.onManualSwitch = host;
    r.noteSwitched("a", "manual");
    expect(host).toHaveBeenCalledTimes(1);
    expect(r.autoFollow("b")).toBe("ignore");
    vi.advanceTimersByTime(5001);
    expect(r.autoFollow("b")).toBe("switch");
  });

  it("自动切不通知宿主、也不给自己上锁", () => {
    const store = storeWith(tab("a", "live"), tab("b", "live"));
    store.activeId = "a";
    const r = new TabRouter(store);
    r.persistLastActive = false;
    const host = vi.fn();
    r.onManualSwitch = host;
    r.noteSwitched("a", "auto");
    expect(host).not.toHaveBeenCalled();
    expect(r.autoFollow("b")).toBe("switch");
  });

  it("上 / 下一个 · 第 N 个：环回；算出来就是当前那个 ⇒ 不切", () => {
    const store = storeWith(tab("a", "live"), tab("b", "live"), tab("c", "live"));
    store.activeId = "a";
    const r = new TabRouter(store);
    expect(r.cycleTarget(1)).toBe("b");
    expect(r.cycleTarget(-1)).toBe("c");
    expect(r.indexTarget(1)).toBeNull();
    expect(r.indexTarget(3)).toBe("c");
    expect(r.indexTarget(4)).toBeNull();
  });
});

describe("TabStore：tab 集合那一格", () => {
  it("摘要没变不通知；增一个通知一次；退订后不再收", () => {
    const store = new TabStore();
    const fn = vi.fn();
    const off = store.subscribe(fn);
    store.notify();
    expect(fn).not.toHaveBeenCalled();
    store.tabs.set("a", tab("a", "live"));
    store.notify();
    expect(fn).toHaveBeenCalledTimes(1);
    store.notify();
    expect(fn).toHaveBeenCalledTimes(1);
    off();
    store.tabs.delete("a");
    store.notify();
    expect(fn).toHaveBeenCalledTimes(1);
  });
});
