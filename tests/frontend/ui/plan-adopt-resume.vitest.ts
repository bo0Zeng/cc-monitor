/**
 * 计划页两件里界面那一半：接过仓库（pb 的 `adopt`）那一问的形状 · 退回框对已结束的负责人改成［恢复并退回］。
 * 判定都在后端；这里只钉界面把人的那一下原样交给后端、按回包画。期望手写，夹具是合成的中性例子。
 */
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("../../../src/frontend/ui/copy-table", () => ({
  copyText: (k: string, a?: Record<string, unknown>) => (a ? `${k}(${Object.entries(a).map(([x, y]) => `${x}=${String(y)}`).join(",")})` : k),
}));

const calls: { op: string; body: unknown }[] = [];
let reply: unknown = {};

vi.mock("../../../src/frontend/ui/ipc/chan-caller", async (orig) => ({
  ...(await orig<object>()),
  callTyped: (_o: string, op: string, args: unknown) => {
    calls.push({ op, body: args });
    return Promise.resolve(reply);
  },
}));

import { adoptRepo } from "../../../src/frontend/ui/features/plan/plan-reads.ts";
import { openReturn, type ReviewHost, type ReturnTarget } from "../../../src/frontend/ui/features/plan/views/plan-review.ts";
import type { PlanSlice, PlanWho } from "../../../src/frontend/ui/features/plan/plan-reads.ts";

afterEach(() => {
  calls.length = 0;
  document.body.replaceChildren();
});

const flush = (): Promise<void> => new Promise((r) => setTimeout(r, 0));

describe("接过仓库", () => {
  it("带仓库名交 `adopt`，回包里接过来的那一个原样给出", async () => {
    reply = { rc: 0, said: "接过来了", path: null, adopted: { slice: "ledger", path: "repos/ledger", switched: true } };
    const r = await adoptRepo("<local>", "/work", "ledger");
    expect(calls).toEqual([{ op: "plan-command", body: { workspace: "/work", cmd: "adopt", slice: "ledger" } }]);
    expect(r.adopted).toEqual({ slice: "ledger", path: "repos/ledger", switched: true });
  });
  it("回包没说接过来的是哪一个 ⇒ 不当成了", async () => {
    reply = { rc: 0, said: "x", path: null, adopted: null };
    await expect(adoptRepo("<local>", "/work", "ledger")).rejects.toThrow();
  });
});

const who = (alive: boolean): PlanWho => ({ kind: "session", sid: "s-1", parent: null, needs: null, face: { life: alive ? { is: "live", activity: "idle" } : { is: "ended" } } }) as unknown as PlanWho;
const host: ReviewHost = {
  origin: () => "<local>",
  workspace: () => "/work",
  who: () => document.createElement("span"),
  sessionName: () => "甲会话",
  switchTo: () => {},
  resume: () => {},
  ack: () => {},
  next: null,
  reread: () => {},
};
const slice = { name: "ledger" } as unknown as PlanSlice;
const target = (alive: boolean): ReturnTarget => ({ id: "A1", title: "导出", done: true, blockTitle: "底座", owner: who(alive), signer: false });

async function sendReturn(alive: boolean): Promise<{ action: string; note: HTMLElement | null }> {
  reply = { line: "人 · A1 导出：改", to: who(true), result: "delivered", why: null, said: null, screen: null, resumed: !alive };
  openReturn(host, slice, target(alive));
  const ta = document.querySelector<HTMLTextAreaElement>("textarea")!;
  ta.value = "改";
  ta.dispatchEvent(new Event("input"));
  const buttons = [...document.querySelectorAll<HTMLButtonElement>("button")];
  const action = buttons.map((b) => b.textContent ?? "").find((t) => t.startsWith("plan.return.")) ?? "";
  const note = document.querySelector<HTMLElement>('[data-note="resume"]');
  ta.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" }));
  await flush();
  return { action, note };
}

describe("退回框：负责人已结束", () => {
  it("主按钮是［恢复并退回］、框里说一句，送出带 `resume`", async () => {
    const { action, note } = await sendReturn(false);
    expect(action).toBe("plan.return.resumeSend");
    expect(note?.hidden).toBe(false);
    expect(note?.textContent).toBe("sessionState.planReturn.resume(session=甲会话)");
    expect(calls).toHaveLength(1);
    expect(calls[0].body).toMatchObject({ id: "A1", to: "owner", resume: true });
  });
  it("负责人还活着 ⇒ 照旧［退回］、不带 `resume`", async () => {
    const { action, note } = await sendReturn(true);
    expect(action).toBe("plan.return.send");
    expect(note?.hidden).toBe(true);
    expect(calls[0].body).not.toHaveProperty("resume");
  });
});

describe("退回框：带键", () => {
  const submitOnce = async (): Promise<void> => {
    document.querySelector<HTMLTextAreaElement>("textarea")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" }));
    await flush();
  };
  it("同一个框交两次 `key` 相同，另开一个框换一个", async () => {
    // 回 `copy`：框不关，人可以再交一次。
    reply = { line: "人 · A1 导出：改", to: who(true), result: "copy", why: null, said: null, screen: null, resumed: false };
    openReturn(host, slice, target(true));
    const ta = document.querySelector<HTMLTextAreaElement>("textarea")!;
    ta.value = "改";
    ta.dispatchEvent(new Event("input"));
    await submitOnce();
    await submitOnce();
    expect(calls).toHaveLength(2);
    const k1 = (calls[0].body as { key?: unknown }).key;
    expect(typeof k1).toBe("string");
    expect(k1).not.toBe("");
    expect((calls[1].body as { key?: unknown }).key).toBe(k1);

    document.body.replaceChildren();
    openReturn(host, slice, target(true));
    const ta2 = document.querySelector<HTMLTextAreaElement>("textarea")!;
    ta2.value = "改";
    ta2.dispatchEvent(new Event("input"));
    await submitOnce();
    expect(calls).toHaveLength(3);
    expect((calls[2].body as { key?: unknown }).key).not.toBe(k1);
  });
});
