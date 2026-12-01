/**
 * 会话账号面板中间那一块（`rot-session.ts`，目标 `{sid}`）：提示 · 轮换开关 · 分到的号 · 理由 · 同池，顺序折在「更多」；手势翻成哪条 typed 命令。
 * 策略只在设置页一处：这里没有策略下拉 · 编辑策略 · 号牌 · 总体设置 · 模拟。读写都经 `rot-reads.ts` · `chan-caller`（这里桩住）。期望手写。
 */
import { beforeEach, describe, expect, it, vi } from "vitest";
import { ChanError } from "../../../src/comms/inward/chan";

const calls: { name: string; req: unknown }[] = [];
/** 同池那一行点会话名 ⇒ 跳过去（宿主那一口，这里记下跳去哪条）。 */
const went: string[] = [];
const go = (sid: string): void => {
  went.push(sid);
};
const settingsAt: unknown[] = [];
vi.mock("../../../src/frontend/ui/open-settings", () => ({
  openSettingsWindow: vi.fn(async (_t: unknown, at: unknown) => {
    settingsAt.push(at);
  }),
}));
const refuse = new Map<string, string>();
// 会话那一形只经取数那一处问（`acct-center` → `readSessionView`），问回来落进 store、面板照 store 画。
vi.mock("../../../src/frontend/ui/features/accounts/rotation/rotation-view-reads", () => ({
  readSessionView: vi.fn(async (_o: string, sid: string) => {
    calls.push({ name: "rotation-view", req: { sid } });
    if (shown.gate) await shown.gate;
    if (shown.fail !== null) throw new Error(shown.fail);
    return shown.view;
  }),
}));
vi.mock("../../../src/frontend/ui/ipc/chan-caller", async (orig) => ({
  ...(await orig<typeof import("../../../src/frontend/ui/ipc/chan-caller")>()),
  callTyped: vi.fn(async (_o: string, name: string, req: unknown) => {
    calls.push({ name, req });
    const code = refuse.get(name);
    if (code) {
      refuse.delete(name);
      throw new ChanError({ layer: "peer", why: "refused", body: new TextEncoder().encode(JSON.stringify({ code, said: `那台说：${code}` })) }, `那台说：${code}`);
    }
    return {};
  }),
}));

import { mountSessionRotation } from "../../../src/frontend/ui/features/accounts/rotation/rot-session";
import { closeMenu } from "../../../src/frontend/ui/kit/menu";
import { appStore, putIn } from "../../../src/frontend/ui/app-store";
import { copyText } from "../../../src/frontend/ui/copy-table";
import type { RotationStrategiesReply } from "../../../src/frontend/ui/generated/accounts/RotationStrategiesReply";
import type { RotationViewReply } from "../../../src/frontend/ui/generated/accounts/RotationViewReply";

const LIST: RotationStrategiesReply = { strategies: [{ id: "按权重轮换", description: "第一句说明\n后面还有一段", summary: "第一句说明", rev: "h:1", remove: { enabled: false, why: "夹具·新会话在用这份" }, plan: true, tzUnknown: false, hand: false }], plan: "按权重轮换", oldScripts: 0 };
const VIEW: RotationViewReply = {
  now: 1,
  nowText: "00:00",
  title: "夹具会话",
  strategy: LIST.strategies[0],
  board: { all: [{ key: "close", kind: "percent", label: "夹具·容差", v: 25, num: 25, from: "own", min: 0, max: 100 }], rows: [] },
  start: "work",
  current: "team",
  lineup: [
    { account: "team", group: "use", state: "夹具·在用", movable: false },
    { account: "work", group: "next", state: "夹具·下一个", movable: true },
  ],
  manual: false,
  off: [],
  accounts: [{ account: "work", plate: { color: 0, label: "work", text: "wo" }, meters: [{ key: "5h", label: "5h", used: 99, full: false }, { key: "7d", label: "7d", used: 1, full: false }], kind: "sub", windows: [{ key: "5h", span: 18_000, open: true, used: 99 }, { key: "7d", span: 604_800, open: true, used: 1 }], login: "ok", blocked: { why: "used", text: "后端写的那一句" } }],
  listed: 1,
  decision: null,
  log: [],
  hints: [],
  can: { reorder: true, off: true },
  seat: { account: "team", why: "夹具·留在 team 的那一句", mates: [{ sid: "s2", title: "夹具·写文档", account: "work" }] },
  join: {
    value: "machine",
    choices: [
      { value: null, label: "夹具·不轮换", shown: "夹具·不轮换", enabled: true },
      { value: "machine", label: "夹具·本机池", shown: "夹具·本机池 · 按权重轮换", enabled: true },
      { value: { own: "按权重轮换" }, label: "按权重轮换", shown: "夹具·自己一份 · 按权重轮换", enabled: true, head: "夹具·组名" },
      { value: { own: "坏的" }, label: "坏的", shown: "夹具·自己一份 · 坏的", enabled: false, why: "夹具·读不懂" },
    ],
  },
};
/** 「轮换」那一格（kit 下拉的框）。 */
const joinBox = (root: HTMLElement): HTMLButtonElement => root.querySelector<HTMLButtonElement>('[data-rot-seat] [data-rot-join]')!;
/** 点开那一格、点字是 `label` 的那一项。 */
const pickJoin = (root: HTMLElement, label: string): void => {
  joinBox(root).click();
  const item = [...document.querySelectorAll<HTMLButtonElement>('body > [role="menu"] [role^="menuitem"]')].find((b) => b.textContent?.includes(label));
  expect(item, `下拉里有「${label}」`).toBeDefined();
  item!.click();
};
/** 开着的下拉里「夹具·组名」那一行紧跟着的那一项的字（没有那一行 ⇒ null）。 */
const headedItem = (): string | null => {
  const h = [...document.querySelectorAll<HTMLElement>('body > [role="menu"] [role="presentation"]')].find((e) => e.textContent === "夹具·组名");
  return h?.nextElementSibling?.textContent ?? null;
};
/** `gate` 有 ⇒ `rotation-view` 的回包等它放行才回（按下之前就发出去、按着时才回来的那一次）。 */
const shown: { view: RotationViewReply; gate: Promise<void> | null; fail: string | null } = { view: VIEW, gate: null, fail: null };

const settle = async (): Promise<void> => {
  for (let i = 0; i < 8; i++) await Promise.resolve();
};
const rows = (root: HTMLElement): HTMLElement[] => [...root.querySelectorAll<HTMLElement>("[data-rot-row]")];
const boxes = (root: HTMLElement): void =>
  rows(root).forEach((r, k) => (r.getBoundingClientRect = () => ({ left: 0, right: 300, top: k * 48, bottom: k * 48 + 40, width: 300, height: 40, x: 0, y: k * 48, toJSON: () => ({}) })));

beforeEach(() => {
  calls.length = 0;
  went.length = 0;
  settingsAt.length = 0;
  refuse.clear();
  shown.view = VIEW;
  shown.gate = null;
  shown.fail = null;
  appStore.sessionRotation.set(new Map());
});

describe("读取：只照 store 那一格画", () => {
  it("★ 那一格还没有 ⇒ 只出读取中那一句，自己不问；那一格来了 ⇒ 照它画，不再问", async () => {
    const m = mountSessionRotation("<local>", "s1", go);
    await settle();
    expect(m.root.querySelector("[data-intent=info]")?.textContent).toBe(copyText("kit.state.reading"));
    expect(m.root.querySelector("[data-rot-seat]")).toBeNull();
    expect(calls.filter((c) => c.name === "rotation-view"), "挂上不自己问").toEqual([]);
    putIn(appStore.sessionRotation, "s1", { origin: "<local>", read: VIEW });
    expect(m.root.querySelector("[data-intent=info]"), "读到了 ⇒ 读取中摘掉").toBeNull();
    expect(m.root.querySelector("[data-rot-seat] [data-rot-plate]")?.getAttribute("data-rot-plate")).toBe("team");
    expect(calls.filter((c) => c.name === "rotation-view"), "照 store 画，不再问").toEqual([]);
  });

  it("★ 重读读不出 ⇒ 红条 ＋［重试］，上次所知的照留；点［重试］再问一次", async () => {
    putIn(appStore.sessionRotation, "s1", { origin: "<local>", read: VIEW });
    const m = mountSessionRotation("<local>", "s1", go);
    shown.fail = "夹具·断开";
    await m.refresh();
    const bar = m.root.querySelector<HTMLElement>("[data-intent=error]")!;
    expect(bar.textContent).toContain("夹具·断开");
    expect(m.root.querySelector("[data-rot-seat]"), "上次所知的照留").not.toBeNull();
    shown.fail = null;
    calls.length = 0;
    bar.querySelector<HTMLButtonElement>("button")!.click();
    await settle();
    expect(calls.map((c) => c.name)).toEqual(["rotation-view"]);
    expect(m.root.querySelector("[data-intent=error]")).toBeNull();
  });

  it("★ 读不出之后推送那一路读成（store 那一格换了新的）⇒ 红条摘掉，不用手点［重试］", async () => {
    putIn(appStore.sessionRotation, "s1", { origin: "<local>", read: VIEW });
    const m = mountSessionRotation("<local>", "s1", go);
    shown.fail = "夹具·断开";
    await m.refresh();
    expect(m.root.querySelector("[data-intent=error]")).not.toBeNull();
    putIn(appStore.sessionRotation, "s1", { origin: "<local>", read: { ...VIEW, seat: { account: "team", mates: [] } } });
    expect(m.root.querySelector("[data-intent=error]"), "那一格读成了 ⇒ 红条摘掉").toBeNull();
    expect(m.root.dataset.stale).toBe("false");
  });
});

describe("整屏：轮换开关 · 分到的号 · 理由 · 同池，顺序折在「更多」", () => {
  it("★ 读的是会话那一形（不带推几小时）；没有策略下拉 ·［编辑策略］· 说明 · 号牌 · 总体设置 · 模拟", async () => {
    const m = mountSessionRotation("<local>", "s1", go);
    await m.refresh();
    expect(calls.find((c) => c.name === "rotation-view")?.req).toEqual({ sid: "s1" });
    expect(m.root.querySelector(`button[aria-label="${copyText("rot.top.pick")}"]`), "会话侧不选策略").toBeNull();
    expect(m.root.textContent).not.toContain("第一句说明");
    expect(m.root.querySelector("[data-rot-card]"), "没有号牌").toBeNull();
    expect(m.root.textContent).not.toContain(copyText("rot.h.sim"));
    expect(m.root.textContent).not.toContain("夹具·容差");
  });

  it("★ 在池里：那一格框上 ＝ 选中那一项的 shown · 号牌 ＝ seat.account · 理由一行 ＝ seat.why 原样 · 同池一行列每条的标题与号牌；没有别的成员 ⇒ 不出同池一行", async () => {
    const m = mountSessionRotation("<local>", "s1", go);
    await m.refresh();
    expect(joinBox(m.root).textContent).toContain("夹具·本机池 · 按权重轮换");
    expect(m.root.querySelector("[data-rot-seat]")?.textContent).toContain(copyText("rot.seat.at"));
    expect(m.root.querySelector("[data-rot-seat] [data-rot-plate]")?.getAttribute("data-rot-plate")).toBe("team");
    expect(m.root.querySelector("[data-rot-why]")?.textContent).toBe("夹具·留在 team 的那一句");
    const mates = m.root.querySelector<HTMLElement>("[data-rot-mates]")!;
    expect(mates.textContent).toContain(copyText("rot.seat.mates"));
    expect(mates.textContent).toContain("夹具·写文档");
    expect([...mates.querySelectorAll("[data-rot-plate]")].map((e) => e.getAttribute("data-rot-plate"))).toEqual(["work"]);
    mates.querySelector<HTMLButtonElement>('[data-rot-mate-sid="s2"]')!.click();
    expect(went, "点会话名 ⇒ 跳到那条会话").toEqual(["s2"]);
    shown.view = { ...VIEW, seat: { account: "team", mates: [] } };
    await m.refresh();
    expect(m.root.querySelector("[data-rot-mates]")).toBeNull();
    expect(m.root.querySelector("[data-rot-why]"), "没给理由 ⇒ 不出那一行").toBeNull();
  });

  it("★ 停发：轮换着、没分到号 ⇒ 那一格旁写后端那一句（seat.hold），不出号牌", async () => {
    shown.view = { ...VIEW, seat: { hold: "夹具·停到 14:05", mates: [] } };
    const m = mountSessionRotation("<local>", "s1", go);
    await m.refresh();
    const row = m.root.querySelector<HTMLElement>("[data-rot-seat]")!;
    expect(row.textContent).toContain("夹具·停到 14:05");
    expect(row.querySelector("[data-rot-plate]")).toBeNull();
  });

  it("★ 不轮换：那一格是「不轮换」·「只用」开会话那一刻的号；选本机池 ⇒ rotation-join pool \"machine\"，选自己一份 ⇒ pool {own}，成了重读；读不懂的那份灰着点不了", async () => {
    shown.view = { ...VIEW, strategy: null, seat: undefined, can: { reorder: false, off: false }, join: { ...VIEW.join!, value: null } };
    const m = mountSessionRotation("<local>", "s1", go);
    document.body.replaceChildren(m.root);
    await m.refresh();
    expect(joinBox(m.root).textContent).toContain("夹具·不轮换");
    expect(m.root.querySelector("[data-rot-seat]")?.textContent).toContain(copyText("rot.seat.only"));
    expect(m.root.querySelector("[data-rot-seat] [data-rot-plate]")?.getAttribute("data-rot-plate")).toBe("team");
    const reads = calls.filter((c) => c.name === "rotation-view").length;
    pickJoin(m.root, "夹具·本机池");
    await settle();
    expect(calls.filter((c) => c.name === "rotation-join").map((c) => c.req)).toEqual([{ sid: "s1", pool: "machine" }]);
    expect(calls.filter((c) => c.name === "rotation-view").length).toBe(reads + 1);
    pickJoin(m.root, "按权重轮换");
    await settle();
    expect(calls.filter((c) => c.name === "rotation-join").at(-1)?.req).toEqual({ sid: "s1", pool: { own: "按权重轮换" } });
    joinBox(m.root).click();
    const broken = [...document.querySelectorAll<HTMLButtonElement>('body > [role="menu"] [role^="menuitem"]')].find((b) => b.textContent?.includes("坏的"));
    expect(broken?.getAttribute("aria-disabled") ?? String(broken?.disabled), "读不懂的那份灰着").toMatch(/true/);
    expect(headedItem(), "组名插在带 head 的那一项前").toContain("按权重轮换");
    broken?.click();
    await settle();
    expect(calls.filter((c) => c.name === "rotation-join").at(-1)?.req, "灰着的点了不交").toEqual({ sid: "s1", pool: { own: "按权重轮换" } });
    closeMenu();
    shown.view = VIEW;
    await m.refresh();
    pickJoin(m.root, "夹具·不轮换");
    await settle();
    expect(calls.filter((c) => c.name === "rotation-join").at(-1)?.req).toEqual({ sid: "s1", pool: null });
  });

  it("★ 组名照后端的 head 摆、不看值的形状：head 挪到别的项上，组名跟着走", async () => {
    const choices = VIEW.join!.choices.map((c) => ({ ...c, head: c.label === "坏的" ? "夹具·组名" : undefined }));
    shown.view = { ...VIEW, join: { ...VIEW.join!, choices } };
    const m = mountSessionRotation("<local>", "s1", go);
    document.body.replaceChildren(m.root);
    await m.refresh();
    joinBox(m.root).click();
    expect(headedItem()).toContain("坏的");
    expect(document.querySelectorAll('body > [role="menu"] [role="presentation"]').length, "只有一行组名").toBe(1);
    closeMenu();
  });

  it("★ 自己一份那份改过了：提示行［载入新版］交 rotation-join 同一份；本机池那几条交 rotation-plan", async () => {
    const newer = { hint: { k: "newer" as const }, tone: "plain" as const, text: "夹具·这份改过了" };
    shown.view = { ...VIEW, hints: [newer], join: { ...VIEW.join!, value: { own: "按权重轮换" } } };
    const m = mountSessionRotation("<local>", "s1", go);
    document.body.replaceChildren(m.root);
    await m.refresh();
    const load = (): HTMLButtonElement => m.root.querySelector<HTMLButtonElement>('[data-rot-act="loadNew"]')!;
    load().click();
    await settle();
    expect(calls.filter((c) => c.name === "rotation-join").at(-1)?.req).toEqual({ sid: "s1", pool: { own: "按权重轮换" } });
    expect(calls.some((c) => c.name === "rotation-plan")).toBe(false);
    shown.view = { ...VIEW, hints: [newer] };
    await m.refresh();
    load().click();
    await settle();
    expect(calls.filter((c) => c.name === "rotation-plan").at(-1)?.req).toEqual({ strategy: "按权重轮换" });
  });

  it("★ 那台拒了 rotation-join ⇒ 框回到原来那一项（回包到了才算换）", async () => {
    const m = mountSessionRotation("<local>", "s1", go);
    document.body.replaceChildren(m.root);
    await m.refresh();
    refuse.set("rotation-join", "no_strategy");
    pickJoin(m.root, "按权重轮换");
    await settle();
    expect(calls.filter((c) => c.name === "rotation-join").map((c) => c.req)).toEqual([{ sid: "s1", pool: { own: "按权重轮换" } }]);
    expect(joinBox(m.root).textContent).toContain("夹具·本机池 · 按权重轮换");
  });

  it("★ 顺序折在「更多」里、默认折着；点开 ⇒ 顺序在，重读之后仍开着（只归界面）", async () => {
    const m = mountSessionRotation("<local>", "s1", go);
    document.body.replaceChildren(m.root);
    await m.refresh();
    const more = (): HTMLElement => m.root.querySelector<HTMLElement>("[data-rot-more]")!;
    const head = (): HTMLButtonElement => more().querySelector<HTMLButtonElement>("[data-fold-head]")!;
    expect(head().getAttribute("aria-expanded")).toBe("false");
    expect(more().querySelector("[data-rot-order]"), "顺序在「更多」里").not.toBeNull();
    head().click();
    await m.refresh();
    expect(head().getAttribute("aria-expanded")).toBe("true");
  });

  it("★ 不轮换 ⇒ 号那几行不可拖、没有勾；点一行 ⇒［立即用］⇒ rotation-use-now，小窗里没有［编辑策略］", async () => {
    shown.view = {
      ...VIEW,
      strategy: null,
      decision: null,
      seat: undefined,
      listed: 0,
      can: { reorder: false, off: false },
      lineup: [
        { account: "team", group: "use", state: "夹具·在用", movable: false },
        { account: "work", group: "next", state: "夹具·备着", movable: false },
      ],
    };
    const m = mountSessionRotation("<local>", "s1", go);
    document.body.replaceChildren(m.root);
    await m.refresh();
    expect(m.root.querySelector("[data-rot-order]")).not.toBeNull();
    expect(m.root.querySelector("[data-rot-handle]"), "不轮换没有把手").toBeNull();
    expect(m.root.querySelector('[data-rot-order] input[type="checkbox"]'), "不轮换没有「先不用」的勾").toBeNull();
    expect(m.root.textContent).not.toContain(copyText("rot.h.orderHint"));
    boxes(m.root);
    rows(m.root)[1].dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0, clientX: 10, clientY: 60 }));
    document.dispatchEvent(new MouseEvent("pointerup", { bubbles: true, clientX: 10, clientY: 60 }));
    const pop = document.querySelector<HTMLElement>("[data-rot-pop]")!;
    expect([...pop.querySelectorAll("button")].map((b) => b.textContent)).toEqual([copyText("rot.order.useNow")]);
    [...pop.querySelectorAll("button")][0].click();
    await settle();
    expect(calls.filter((c) => c.name === "rotation-use-now").map((c) => c.req)).toEqual([{ sid: "s1", account: "work" }]);
  });
});

describe("顺序：命令与回包", () => {
  it("★ 勾 ⇒ rotation-temp off；拖到第一格 ⇒ move 到第 0 格，碰上用不了（unusable）⇒ 滑回，顺序上方写那一句（整句是后端写的）", async () => {
    const m = mountSessionRotation("<local>", "s1", go);
    document.body.replaceChildren(m.root);
    await m.refresh();
    rows(m.root)[1].querySelector<HTMLInputElement>('input[type="checkbox"]')!.click();
    await settle();
    expect(calls.find((c) => c.name === "rotation-temp")?.req).toEqual({ sid: "s1", op: { off: { account: "work", off: true } } });
    boxes(m.root);
    refuse.set("rotation-temp", "unusable");
    rows(m.root)[1].dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0, clientX: 10, clientY: 60 }));
    document.dispatchEvent(new MouseEvent("pointermove", { bubbles: true, clientX: 10, clientY: 10 }));
    document.dispatchEvent(new MouseEvent("pointerup", { bubbles: true, clientX: 10, clientY: 10 }));
    await settle();
    expect(calls.filter((c) => c.name === "rotation-temp").at(-1)?.req).toEqual({ sid: "s1", op: { move: { account: "work", to: 0 } } });
    expect(m.root.querySelector('[data-rot-order] [role="status"]')?.textContent, "被拒那一句照回包 said 原样摆").toBe("那台说：unusable");
  });

  it("★ 勾上按着时来推送 ⇒ 照读，那一勾不被摘下；松开点下去 ⇒ rotation-temp off，之后读一次", async () => {
    const m = mountSessionRotation("<local>", "s1", go);
    document.body.replaceChildren(m.root);
    await m.refresh();
    const tick = rows(m.root)[1].querySelector<HTMLInputElement>('input[type="checkbox"]')!;
    const seen: Node[] = [];
    const watch = new MutationObserver((ms) => ms.forEach((x) => seen.push(...x.removedNodes)));
    watch.observe(document.body, { childList: true, subtree: true });
    tick.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
    calls.length = 0;
    await m.refresh();
    await settle();
    expect(calls.map((c) => c.name), "推送照读").toContain("rotation-view");
    expect(seen.some((n) => n.contains(tick)), "按着的勾被摘下过").toBe(false);
    tick.dispatchEvent(new MouseEvent("pointerup", { bubbles: true, button: 0 }));
    tick.click();
    await new Promise((r) => setTimeout(r, 0));
    await settle();
    watch.disconnect();
    expect(calls.map((c) => c.name)).toContain("rotation-temp");
    expect(calls.find((c) => c.name === "rotation-temp")?.req).toEqual({ sid: "s1", op: { off: { account: "work", off: true } } });
    expect(calls.map((c) => c.name)).toContain("rotation-view");
  });

  it("★ 按下之前发出去的那次重读在按着时回来 ⇒ 先不换（那一勾不被摘下）；松开之后下一拍照那一份画", async () => {
    const m = mountSessionRotation("<local>", "s1", go);
    document.body.replaceChildren(m.root);
    await m.refresh();
    const tick = rows(m.root)[1].querySelector<HTMLInputElement>('input[type="checkbox"]')!;
    let open = (): void => {};
    shown.gate = new Promise<void>((r) => (open = r));
    const flying = m.refresh();
    await settle();
    const seen: Node[] = [];
    const watch = new MutationObserver((ms) => ms.forEach((x) => seen.push(...x.removedNodes)));
    watch.observe(document.body, { childList: true, subtree: true });
    tick.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
    open();
    await flying;
    await settle();
    expect(seen.some((n) => n.contains(tick)), "按着的勾被摘下过").toBe(false);
    shown.gate = null;
    calls.length = 0;
    tick.dispatchEvent(new MouseEvent("pointerup", { bubbles: true, button: 0 }));
    await new Promise((r) => setTimeout(r, 0));
    await settle();
    watch.disconnect();
    expect(tick.isConnected, "松开之后照那一份画").toBe(false);
  });

  it("★ 轮换那一格按着时来推送 ⇒ 那一颗不被摘下；松开之后下一拍照那一份画", async () => {
    const m = mountSessionRotation("<local>", "s1", go);
    document.body.replaceChildren(m.root);
    await m.refresh();
    const sw = joinBox(m.root);
    const seen: Node[] = [];
    const watch = new MutationObserver((ms) => ms.forEach((x) => seen.push(...x.removedNodes)));
    watch.observe(document.body, { childList: true, subtree: true });
    sw.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
    await m.refresh();
    await settle();
    expect(seen.some((n) => n.contains(sw)), "按着的那一颗被摘下过").toBe(false);
    sw.dispatchEvent(new MouseEvent("pointerup", { bubbles: true, button: 0 }));
    await new Promise((r) => setTimeout(r, 0));
    await m.refresh();
    await settle();
    await new Promise((r) => setTimeout(r, 0));
    watch.disconnect();
    expect(m.root.querySelector("[data-rot-seat] [data-rot-join]"), "松开之后照那一份画").not.toBeNull();
  });

  it("★ 勾上按着时切走窗口（没有 pointerup）⇒ 不卡在按着：推送照常读、照常画", async () => {
    const m = mountSessionRotation("<local>", "s1", go);
    document.body.replaceChildren(m.root);
    await m.refresh();
    const tick = rows(m.root)[1].querySelector<HTMLInputElement>('input[type="checkbox"]')!;
    tick.dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0 }));
    window.dispatchEvent(new Event("blur"));
    await new Promise((r) => setTimeout(r, 0));
    await settle();
    calls.length = 0;
    await m.refresh();
    expect(calls.map((c) => c.name)).toContain("rotation-view");
    expect(tick.isConnected, "放开了 ⇒ 照常重画").toBe(false);
  });

  it("★ 拿着一行时来推送 ⇒ 读了也不重画那几行；放下回包成了 ⇒ 读一次、照后端画", async () => {
    const m = mountSessionRotation("<local>", "s1", go);
    document.body.replaceChildren(m.root);
    await m.refresh();
    boxes(m.root);
    rows(m.root)[1].dispatchEvent(new MouseEvent("pointerdown", { bubbles: true, button: 0, clientX: 10, clientY: 60 }));
    document.dispatchEvent(new MouseEvent("pointermove", { bubbles: true, clientX: 10, clientY: 10 }));
    calls.length = 0;
    await m.refresh();
    expect(rows(m.root)[1].dataset.lifted, "拿着的那一行还在手上").toBe("true");
    calls.length = 0;
    document.dispatchEvent(new MouseEvent("pointerup", { bubbles: true, clientX: 10, clientY: 10 }));
    await settle();
    expect(calls.map((c) => c.name)).toEqual(["rotation-temp", "rotation-view"]);
  });
});
