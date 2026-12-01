// 「这个会话此刻在那台哪个终端里」调用方那一侧（`sessions-where.ts`）：问会话所在那台的 `sessions-where`，入参只交 sid（照给的先后）；
// 回包逐条照搬成样子、与 sids 同序；那台拒了 ⇒ 抛的那一句前面带上是哪台；`standingOf` 问不到 ⇒ undefined（不知道 ≠ 不在）。
import { describe, it, expect, vi, beforeEach } from "vitest";

const sent: { origin: string; op: string; body: unknown }[] = [];
let reply: unknown = null;
let refuse: Error | null = null;
vi.mock("../../../src/comms/inward/chan", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../../../src/comms/inward/chan")>()),
  chan: {
    call: async (origin: string, op: string, body: Uint8Array) => {
      sent.push({ origin, op, body: JSON.parse(new TextDecoder().decode(body)) });
      if (refuse) throw refuse;
      return new TextEncoder().encode(JSON.stringify(reply));
    },
  },
}));

import { ChanError } from "../../../src/comms/inward/chan";
import { standingOf, standingsOf } from "../../../src/frontend/ui/features/sessions/sessions-where";

/** 夹具只造结构：终端句柄 · 恢复放哪原样过，这里不看里面。 */
const term = (h: string) => ({ host: "tmux", handle: h }) as never;
const run = { where: "tmux" } as never;

beforeEach(() => {
  sent.length = 0;
  reply = null;
  refuse = null;
});

describe("会话在哪台哪个终端里", () => {
  it("★ 问那台的 sessions-where、只交 sid（照给的先后）；回包逐条照搬、与 sids 同序", async () => {
    reply = {
      results: [
        { sid: "s2", standing: "running", names: ["t-a"], terminals: [term("h-a")], run },
        { sid: "s1", standing: "none", names: [], terminals: [], run },
      ],
    };
    const got = await standingsOf("devbox", ["s2", "s1"]);
    expect(sent).toEqual([{ origin: "devbox", op: "sessions-where", body: { sids: ["s2", "s1"] } }]);
    expect(got).toEqual([
      { kind: "running", names: ["t-a"], terminals: [term("h-a")], run },
      { kind: "none", names: [], terminals: [], run },
    ]);
  });

  it("★ 那台拒了 ⇒ 抛，那一句带上是哪台与那台那一句；standingOf 问不到 ⇒ undefined", async () => {
    const body = new TextEncoder().encode(JSON.stringify({ code: "refused", said: "核心·不答" }));
    refuse = new ChanError({ layer: "peer", why: "refused", body }, "核心·不答");
    await expect(standingsOf("devbox", ["s1"])).rejects.toThrow(/核心·不答/);
    await expect(standingsOf("devbox", ["s1"])).rejects.toThrow(/devbox/);
    expect(await standingOf("devbox", "s1")).toBeUndefined();
  });
});
