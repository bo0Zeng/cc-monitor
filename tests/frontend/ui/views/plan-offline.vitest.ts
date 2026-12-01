/**
 * 计划页机器条：那台 `plan-list` 读不成时离线不离线照核心判的「没够着那台」（没发出去且断在路上），
 * 别的失败照那一句摆；条上称呼那台照机器名、不写键。文案 mock 成「键(参数)」，看得出取的是哪一条、带的是什么。
 */
import { describe, expect, it, vi } from "vitest";

vi.mock("../../../../src/frontend/ui/copy-table", () => ({
  copyText: (k: string, a?: Record<string, unknown>) => (a ? `${k}(${Object.entries(a).map(([x, y]) => `${x}=${String(y)}`).join(",")})` : k),
}));

import { listFailure, PlanView } from "../../../../src/frontend/ui/features/plan/views/plan.ts";
import { ChanError } from "../../../../src/comms/inward/chan.ts";
import { noteMachine } from "../../../../src/frontend/ui/ipc/chan-caller.ts";
import type { Machine } from "../../../../src/frontend/ui/ipc/origin.ts";
import type { PlanList } from "../../../../src/frontend/ui/features/plan/plan-reads.ts";

const hop = (reach: "NotSent" | "Sent" | "Unknown", why: "Unreachable" | "Dropped" | "Overrun" | "Full", said = "通道·那一句"): ChanError =>
  new ChanError({ layer: "hop", at: { idx: 0, tag: "open" }, reach, why } as ConstructorParameters<typeof ChanError>[0], said);

describe("离线照核心判的没够着那台", () => {
  it("没发出去、断在路上（Unreachable · Dropped）⇒ 离线", () => {
    expect(listFailure(hop("NotSent", "Unreachable")).offline).toBe(true);
    expect(listFailure(hop("NotSent", "Dropped")).offline).toBe(true);
  });

  it("没发出去但是期限到了 · 本侧满了 ⇒ 不离线，那一句原样", () => {
    for (const why of ["Overrun", "Full"] as const) {
      const f = listFailure(hop("NotSent", why, `通道·${why}`));
      expect(f.offline, why).toBe(false);
      expect(f.said).toBe(`通道·${why}`);
    }
  });

  it("发出去没回话 · 那台答了失败 ⇒ 不离线，那一句原样", () => {
    expect(listFailure(hop("Sent", "Dropped", "通道·没回话"))).toEqual({ offline: false, said: "通道·没回话" });
    expect(listFailure(hop("Unknown", "Unreachable", "通道·不知道"))).toEqual({ offline: false, said: "通道·不知道" });
    const refused = new ChanError({ layer: "peer", why: "refused", body: new TextEncoder().encode("{}") } as ConstructorParameters<typeof ChanError>[0], "那台·拒了");
    expect(listFailure(refused)).toEqual({ offline: false, said: "那台·拒了" });
  });
});

type Inner = { build(): HTMLElement; renderStrips(): void; stripsEl: HTMLElement; current: unknown; per: Map<Machine, unknown> };

/** 那台读不成、手上有上一份：机器条那一行的字。 */
const stripText = (e: unknown): string => {
  const origin = "box-k" as Machine;
  noteMachine(origin, { name: "〈台甲〉", offlineSaid: "成品·台甲离线" });
  const v = new PlanView() as unknown as Inner;
  v.build();
  v.current = { origin, workspace: "/w", name: "s" };
  v.per.set(origin, { state: "failed", ...listFailure(e), prev: { workspaces: [] } as unknown as PlanList, at: null });
  v.renderStrips();
  return v.stripsEl.textContent ?? "";
};

describe("机器条", () => {
  it("离线 ⇒ 那台成品里连接层写好的离线那一句 ＋［重新连接］，不写键", () => {
    const t = stripText(hop("NotSent", "Unreachable"));
    expect(t).toContain("成品·台甲离线");
    expect(t).toContain("history.list.reconnect");
    expect(t).not.toContain("box-k");
  });

  it("读不成又不离线 ⇒ 机器名 ＋ 那一句，有［重试］", () => {
    const t = stripText(hop("Sent", "Overrun", "通道·没回话"));
    expect(t).toContain("kit.text.machineSaid(machine=〈台甲〉,said=通道·没回话)");
    expect(t).toContain("front.act.retry");
    expect(t).not.toContain("成品·台甲离线");
    expect(t).not.toContain("box-k");
  });
});
