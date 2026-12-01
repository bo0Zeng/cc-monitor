/**
 * S4a：**跨分节同步**的行为测试 —— 这才是要交付的东西。
 *
 * `machine-context.vitest.ts` 钉的是 store 本体；这里钉的是「四块真的接上去了」。
 * 记的病是：几块分节各维护一份 `this.origin`，用户在一处切了机器，另外几处还停在上一台。
 *
 * 用 cc-bus 驾驶舱做主验：它的下拉既能驱动共用 store，也跟着 store 走（机器详情页切页那条真实路径）。
 */
import { describe, it, expect, vi, beforeEach } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(), Channel: class {} }));
// 本机后端机器表里「连接这台」开着的那几台远端（驾驶舱的下拉照它）。
vi.mock("../../../../src/frontend/ui/machine-feed", async (orig) => ({ ...(await orig<object>()), readRemoteNames: () => Promise.resolve(["devbox", "nano"]) }));
// 账号经 `account-reads.ts` 问那台：换替身，回空清单。
vi.mock("../../../../src/frontend/ui/features/accounts/account-reads", () => ({
  fetchAccounts: vi.fn().mockResolvedValue({ accounts: [] }),
}));

import { invoke } from "@tauri-apps/api/core";
import { CcBusSection } from "../../../../src/frontend/ui/features/bus/views/cc-bus-section";
import {
  getCurrentMachine,
  setCurrentMachine,
  __resetMachineContextForTests,
} from "../../../../src/frontend/ui/machine-context";
import { LOCAL } from "../../../../src/frontend/ui/ipc/origin";
import { machineName } from "../../../../src/frontend/ui/ipc/chan-caller";
import { closeMenu } from "../../../../src/frontend/ui/kit/menu";

const mockInvoke = invoke as unknown as ReturnType<typeof vi.fn>;

const ORIGINS = ["devbox", "nano"];

function routeInvoke(cmd: string): unknown {
  switch (cmd) {
    case "read_cc_bus_state":
      return { agents: [], skipped: 0 };
    // 钩子诊断改走通道（`chan_call`）：本条不看它的结果，落 `default`。
    default:
      return undefined;
  }
}

/** 起一块分节并等它把 origin 下拉填好。 */
async function settle(): Promise<void> {
  for (let i = 0; i < 10; i++) await new Promise((r) => setTimeout(r, 0));
}

/** 驾驶舱的机器下拉（kit 的下拉）：此刻是哪台 · 面板里列的那几项的字 · 点一项（照字）。 */
interface BusPick {
  value: string;
  labels(): string[];
  pick(label: string): void;
}

function selOf(el: HTMLElement, cls: string): BusPick {
  const s = el.querySelector<HTMLButtonElement>(`.${cls}`);
  if (!s) throw new Error(`select not found: ${cls}`);
  const items = (): HTMLElement[] => {
    s.click();
    return [...document.querySelectorAll<HTMLElement>('body > [role="menu"] [role^="menuitem"]')];
  };
  return {
    get value() {
      return s.dataset.value ?? "";
    },
    labels: () => {
      const got = items().map((b) => b.textContent ?? "");
      closeMenu();
      return got;
    },
    pick: (label) => {
      const hit = items().find((b) => b.textContent === label);
      if (!hit) throw new Error(`下拉里没有「${label}」`);
      hit.click();
    },
  };
}

beforeEach(() => {
  __resetMachineContextForTests();
  mockInvoke.mockReset();
  mockInvoke.mockImplementation((cmd: string) =>
    Promise.resolve(routeInvoke(cmd)),
  );
});

describe("S4a 跨分节机器同步", () => {
  it("★ 在 cc-bus 驾驶舱里切机器 → 共用 store 跟着变（别的分节都只跟随 store）", async () => {
    const bus = new CcBusSection();
    await settle();
    const busSel = selOf(bus.element, "cc-bus-origin");
    // P4a：驾驶舱的清单 = 远端们 + **末尾一项「本机」**（追加在末尾：`select` 默认取第一项）。
    expect(busSel.labels()).toEqual([...ORIGINS, machineName(LOCAL)]);
    busSel.pick("nano");
    await settle();
    expect(getCurrentMachine()).toBe("nano");
  });

  it("★ 直接驱动 store（= 机器详情页切页那条真实路径）→ 驾驶舱跟上", async () => {
    const bus = new CcBusSection();
    await settle();
    const busSel = selOf(bus.element, "cc-bus-origin");
    setCurrentMachine("nano");
    await settle();
    expect(busSel.value).toBe("nano");
  });

  it("★ P4a：切到「本机」时，驾驶舱**跟着切**（它已经表示得了本机）", async () => {
    // ⚠ 本条原来钉的是「原地不动」，而它自己的注释逐字承认那是**已知的半截状态**：
    // 「这两块的下拉只列远端，**表示不了本机**……乱选一台比不动更糟」。
    // P4a 把驾驶舱那半补上了（后端读面支持 `<local>`，下拉多了「本机」一项）
    // ⇒ 半截状态在这一块不存在了，「原地不动」也就不再是对的行为：
    // store 说切本机、而面板还显示着某台远端，那才是在骗人。
    const bus = new CcBusSection();
    await settle();
    const busSel = selOf(bus.element, "cc-bus-origin");
    busSel.pick("nano");
    await settle();

    setCurrentMachine(LOCAL);
    await settle();
    expect(busSel.value).toBe("<local>"); // 跟着切到「本机」
    // store 与选择器现在是同一个表示（本机 = `LOCAL`），原先那处换算没有了。
    expect(getCurrentMachine()).toBe(LOCAL);
  });

  it("切到清单里没有的机器 → 原地不动（清单还没加载 / 那台已被删）", async () => {
    const bus = new CcBusSection();
    await settle();
    const busSel = selOf(bus.element, "cc-bus-origin");
    const before = busSel.value;
    setCurrentMachine("从来没有过这台");
    await settle();
    expect(busSel.value).toBe(before);
  });

  it("★ 同值重复切换不重复发请求（否则四块互相激起 ssh 往返 = 变相轮询）", async () => {
    const bus = new CcBusSection();
    await settle();
    const busSel = selOf(bus.element, "cc-bus-origin");

    busSel.pick("nano");
    await settle();
    const after1 = mockInvoke.mock.calls.length;

    // 再切同一台三次
    for (let i = 0; i < 3; i++) {
      busSel.pick("nano");
      await settle();
    }
    expect(mockInvoke.mock.calls.length).toBe(after1);
  });
});
