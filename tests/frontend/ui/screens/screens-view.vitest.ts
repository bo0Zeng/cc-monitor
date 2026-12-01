/**
 * 屏幕名单与一格。读口与画面都换成假的：名单照场景答，开流 · 画面记下开了几条、带没带 hold，连上 · 断了由判据按。
 */
import { afterEach, describe, expect, it } from "vitest";
import type { Machine } from "../../../../src/frontend/ui/ipc/origin";
import type { RfbChannel } from "../../../../src/frontend/ui/features/screens/rfb-channel";
import type { Picture, ScreensReads } from "../../../../src/frontend/ui/features/screens/screens-reads";
import { ScreensView } from "../../../../src/frontend/ui/features/screens/screens-view";
import type { ScreenList } from "../../../../src/frontend/ui/generated/screens/ScreenList";
import type { ScreenRow } from "../../../../src/frontend/ui/generated/screens/ScreenRow";
import { copyText } from "../../../../src/frontend/ui/copy-table";

const LOCAL = "<local>";

const row = (screen: string, more: Partial<ScreenRow> = {}): ScreenRow => ({
  screen,
  display: 900,
  width: 1280,
  height: 800,
  size: "1280×800",
  owner: "11111111-2222-3333-4444-555555555555",
  held: false,
  openedMs: 1,
  ...more,
});

interface Opened {
  origin: Machine;
  screen: string;
  hold: boolean;
  closed: boolean;
  /** 关了几次（同一条只该关一次）。 */
  closes: number;
  ch: { said: string | null; detail: string };
  on: { connected(): void; ended(): void };
}

class Fake implements ScreensReads {
  answers = new Map<Machine, () => Promise<ScreenList>>();
  asked: Machine[] = [];
  gave: string[] = [];
  opened: Opened[] = [];
  list(origin: Machine): Promise<ScreenList> {
    this.asked.push(origin);
    return this.answers.get(origin)?.() ?? new Promise(() => {});
  }
  give(_origin: Machine, screen: string) {
    this.gave.push(screen);
    return Promise.resolve({ path: "/x.png", width: 1, height: 1, given: true });
  }
  channel(origin: Machine, screen: string, hold: boolean): RfbChannel {
    const o = { origin, screen, hold, closed: false, closes: 0, ch: { said: null as string | null, detail: "" }, on: { connected() {}, ended() {} } };
    this.opened.push(o);
    return { ...o.ch, close: () => void ((o.closed = true), (o.closes += 1)), get said() { return o.ch.said; }, get detail() { return o.ch.detail; } } as unknown as RfbChannel;
  }
  picture(_t: HTMLElement, ch: RfbChannel, on: { connected(): void; ended(): void }): Picture {
    const o = this.opened[this.opened.length - 1]!;
    o.on = on;
    void ch;
    // 同 noVNC：收掉那一下同步关流、同一拍里叫一声断了。
    return { setViewOnly: () => {}, drop: () => o.on.ended() };
  }
}

const flush = async (): Promise<void> => {
  for (let i = 0; i < 5; i++) await Promise.resolve();
};

let view: ScreensView | null = null;
/** 交进视图的「切到那条会话」收到的那几下。 */
const went: Array<[Machine, string]> = [];
afterEach(() => {
  view?.close();
  view = null;
  went.length = 0;
  document.body.replaceChildren();
});

function open(fake: Fake, machines: Machine[] = [LOCAL, "devbox"]): ScreensView {
  view = new ScreensView(fake, machines, (origin, sid) => went.push([origin, sid]));
  view.open();
  return view;
}

const groups = (): string[] => [...document.querySelectorAll<HTMLElement>("[data-machine]")].map((e) => e.dataset.machine!);
const rowsOf = (): HTMLButtonElement[] => [...document.querySelectorAll<HTMLButtonElement>("[data-screen]")];
const stateText = (): string => document.querySelector<HTMLElement>("[data-foot]")?.textContent ?? "";
const btn = (k: string): HTMLButtonElement => document.querySelector<HTMLButtonElement>(`[data-${k}]`)!;

describe("屏幕名单：按台分组", () => {
  it("两台各答一份 ⇒ 两组、本机在前；空 ⇒「无开着的屏」；还没答的那台是骨架", async () => {
    const f = new Fake();
    f.answers.set(LOCAL, () => Promise.resolve({ screens: [row("qa")] }));
    f.answers.set("devbox", () => Promise.resolve({ screens: [] }));
    f.answers.set("ws", () => new Promise(() => {}));
    open(f, [LOCAL, "devbox", "ws"]);
    await flush();
    expect(groups()).toEqual([LOCAL, "devbox", "ws"]);
    expect(rowsOf().map((r) => r.dataset.screen)).toEqual(["qa"]);
    expect(document.querySelectorAll("[data-none]").length).toBe(1);
    expect(document.querySelector("[data-machine='ws'] + *")?.getAttribute("aria-hidden")).toBe("true");
  });

  it("一台抛 ⇒ 那一组是那一句、另一台照画；答过再抛 ⇒ 那一句与上次那几行同时在", async () => {
    const f = new Fake();
    f.answers.set(LOCAL, () => Promise.resolve({ screens: [row("qa")] }));
    f.answers.set("devbox", () => Promise.reject(new Error("与 devbox 的连接已断开")));
    const v = open(f);
    await flush();
    expect(document.querySelector("[data-down]")?.textContent).toBe("与 devbox 的连接已断开");
    expect(rowsOf().length).toBe(1);
    f.answers.set(LOCAL, () => Promise.reject(new Error("本机后端不在")));
    v.changed(LOCAL);
    await flush();
    expect([...document.querySelectorAll("[data-down]")].map((e) => e.textContent)).toContain("本机后端不在");
    expect(rowsOf().map((r) => r.dataset.screen)).toEqual(["qa"]);
  });

  it("那台推 changed {screens} ⇒ 那台被问一次、照答的那份换", async () => {
    const f = new Fake();
    f.answers.set(LOCAL, () => Promise.resolve({ screens: [] }));
    f.answers.set("devbox", () => Promise.resolve({ screens: [] }));
    const v = open(f);
    await flush();
    const before = f.asked.length;
    f.answers.set("devbox", () => Promise.resolve({ screens: [row("android")] }));
    v.changed("devbox");
    await flush();
    expect(f.asked.slice(before)).toEqual(["devbox"]);
    expect(rowsOf().map((r) => r.dataset.screen)).toEqual(["android"]);
  });

  it("机器表多了一台 ⇒ 那台被问一次", async () => {
    const f = new Fake();
    f.answers.set(LOCAL, () => Promise.resolve({ screens: [] }));
    const v = open(f, [LOCAL]);
    await flush();
    v.machinesMoved([LOCAL, "devbox"]);
    expect(f.asked).toEqual([LOCAL, "devbox"]);
  });
});

describe("屏幕一格：画面 · 接手 · 截一张给 agent", () => {
  async function picked(f: Fake, r: ScreenRow = row("qa")): Promise<ScreensView> {
    f.answers.set(LOCAL, () => Promise.resolve({ screens: [r] }));
    const v = open(f, [LOCAL]);
    await flush();
    rowsOf()[0]!.click();
    return v;
  }

  it("选一行 ⇒ 开不带 hold 的流、状态行「连接中」；连上 ⇒「在看」", async () => {
    const f = new Fake();
    await picked(f);
    expect(f.opened.map((o) => o.hold)).toEqual([false]);
    expect(stateText()).toBe(copyText("machineState.word.connecting"));
    f.opened[0]!.on.connected();
    expect(stateText()).toBe(copyText("screensView.state.viewing"));
  });

  it("接手 ⇒ 开带 hold 的流，开成之后旧流才关、状态行「接手中」、那一行「接手中」；交回 ⇒ 开不带 hold 的", async () => {
    const f = new Fake();
    await picked(f);
    f.opened[0]!.on.connected();
    btn("take").click();
    expect(f.opened.map((o) => o.hold)).toEqual([false, true]);
    expect(f.opened[0]!.closed).toBe(false);
    f.opened[1]!.on.connected();
    expect(f.opened[0]!.closed).toBe(true);
    expect(stateText()).toBe(copyText("screensView.state.holding"));
    expect(document.querySelector<HTMLElement>("[data-held]")?.dataset.held).toBe("mine");
    btn("release").click();
    expect(f.opened[2]!.hold).toBe(false);
  });

  it("正在开的那条被换掉（再点一次接手 · 关视图）⇒ 只收它自己，在看的那条照开着、不弹提示", async () => {
    const f = new Fake();
    const v = await picked(f);
    f.opened[0]!.on.connected();
    btn("take").click();
    btn("take").click();
    expect(f.opened.map((o) => o.closed)).toEqual([false, true, false]);
    expect(stateText()).toBe(copyText("screensView.state.viewing"));
    expect(document.querySelector("[data-cover]")?.hasAttribute("data-shown")).toBe(false);
    expect(f.opened.map((o) => o.closes)).toEqual([0, 1, 0]);
    v.close();
    expect(f.opened.map((o) => o.closed)).toEqual([true, true, true]);
  });

  it("带 hold 的没开成 ⇒ 旧的那条照开着、状态行「在看」", async () => {
    const f = new Fake();
    await picked(f);
    f.opened[0]!.on.connected();
    btn("take").click();
    f.opened[1]!.ch.said = "别处正接手这块屏";
    f.opened[1]!.on.ended();
    expect(f.opened[0]!.closed).toBe(false);
    expect(stateText()).toBe(copyText("screensView.state.viewing"));
  });

  it("名单说别处持有 ⇒ 那一行「别处接手中」、［接手］置灰", async () => {
    const f = new Fake();
    await picked(f, row("qa", { held: true }));
    f.opened[0]!.on.connected();
    expect(document.querySelector<HTMLElement>("[data-held]")?.dataset.held).toBe("elsewhere");
    expect(btn("take").getAttribute("aria-disabled")).toBe("true");
    expect(stateText()).toBe(copyText("screensView.state.elsewhere"));
  });

  it("断了 ⇒ 状态行「未连接」、盖层有那一句与［重连］，不自己再开；按［重连］才多开一条", async () => {
    const f = new Fake();
    await picked(f);
    f.opened[0]!.on.connected();
    f.opened[0]!.ch.said = "假流给的那一句";
    f.opened[0]!.on.ended();
    expect(stateText()).toBe(copyText("detail.value.notConnected"));
    const cover = document.querySelector<HTMLElement>("[data-cover]")!;
    expect(cover.hasAttribute("data-shown")).toBe(true);
    expect(cover.textContent).toContain("假流给的那一句");
    expect(f.opened.length).toBe(1);
    [...cover.querySelectorAll("button")].find((b) => b.textContent?.includes(copyText("screensView.cell.reconnect")))!.click();
    expect(f.opened.length).toBe(2);
  });

  it("选中的屏在新名单里没了 ⇒ 流关、右边回到「选择屏查看」；关视图 ⇒ 流关", async () => {
    const f = new Fake();
    const v = await picked(f);
    f.answers.set(LOCAL, () => Promise.resolve({ screens: [] }));
    v.changed(LOCAL);
    await flush();
    expect(f.opened[0]!.closed).toBe(true);
    expect(document.body.textContent).toContain(copyText("screensView.cell.pick"));
    rowsOf();
    const f2 = new Fake();
    const v2 = await (async () => {
      v.close();
      return picked(f2);
    })();
    v2.close();
    expect(f2.opened[0]!.closed).toBe(true);
  });

  it("［截一张给 agent］⇒ 交后端截、投给主人（有没有主人由后端判，界面不判）", async () => {
    const f = new Fake();
    await picked(f, row("solo", { owner: "" }));
    expect(btn("give").getAttribute("aria-disabled")).toBeNull();
    btn("give").click();
    expect(f.gave).toEqual(["solo"]);
  });
});

describe("屏幕一格：操作者会话", () => {
  const OP = "7ab10002-0000-4000-8000-000000000002";

  it("行里带 operator ⇒ 出［操作者会话］，点了 ⇒ 屏幕那一层关了、切到那条会话", async () => {
    const f = new Fake();
    f.answers.set(LOCAL, () => Promise.resolve({ screens: [row("qa", { operator: OP })] }));
    const v = open(f, [LOCAL]);
    await flush();
    rowsOf()[0]!.click();
    const b = document.querySelector<HTMLButtonElement>("[data-operator]");
    expect(b).not.toBeNull();
    b!.click();
    expect(went).toEqual([[LOCAL, OP]]);
    expect(v.isVisible()).toBe(false);
  });

  it("行里没有 operator ⇒ 不出这一颗", async () => {
    const f = new Fake();
    f.answers.set(LOCAL, () => Promise.resolve({ screens: [row("qa")] }));
    open(f, [LOCAL]);
    await flush();
    rowsOf()[0]!.click();
    expect(document.querySelector("[data-operator]")).toBeNull();
  });
});
