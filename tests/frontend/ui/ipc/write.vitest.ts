/**
 * 统一写口（`ipc/write.ts`）的四种结局：成了 ⇒ 清草稿、重读；别处改过 ⇒ 说后端那句、重读（手上的草稿由页面留着）；
 * 不知道成没成（路上那一层发出后没回话 · 转过去那一跳回码 `unsure`）⇒ 说那句、重读、不清草稿；别的失败 ⇒ 说那句、不重读。
 */
import { describe, it, expect, vi } from "vitest";
import { ChanError } from "../../../../src/comms/inward/chan";
import { unsure, write } from "../../../../src/frontend/ui/ipc/write";

const enc = (o: unknown): Uint8Array => new TextEncoder().encode(JSON.stringify(o));
const refused = (code: string): ChanError => new ChanError({ layer: "peer", why: "refused", body: enc({ code, said: `said ${code}` }) }, `said ${code}`);
const hop = (reach: "NotSent" | "Sent" | "Unknown"): ChanError =>
  new ChanError({ layer: "hop", at: { idx: 0, tag: "wait" }, reach, why: "Dropped" }, `hop ${reach}`);

describe("write：四种结局", () => {
  it("成了 ⇒ ok · 带回包 · 重读一次", async () => {
    const reread = vi.fn(async () => {});
    const clear = vi.fn();
    const end = await write(async () => 7, { reread, clear });
    expect(clear).toHaveBeenCalledTimes(1);
    expect(end).toEqual({ ok: true, value: 7 });
    expect(reread).toHaveBeenCalledTimes(1);
  });

  it("别处改过（码 stale）⇒ stale · 那一句是后端说的 · 重读一次", async () => {
    const code = "stale";
    const reread = vi.fn(async () => {});
    const end = await write(async () => {
      throw refused(code);
    }, { reread });
    expect(end).toEqual({ ok: false, stale: true, unsure: false, said: `said ${code}`, error: expect.any(ChanError) });
    expect(reread).toHaveBeenCalledTimes(1);
  });

  it("★ 不知道成没成（发出后没回话 · 转过去那一跳回 unsure）⇒ unsure · 那一句照说 · 重读一次 · 草稿不清", async () => {
    for (const e of [hop("Unknown"), hop("Sent"), refused("unsure")]) {
      const reread = vi.fn(async () => {});
      const clear = vi.fn();
      const end = await write(async () => {
        throw e;
      }, { reread, clear });
      expect(end).toMatchObject({ ok: false, stale: false, unsure: true, said: e.message });
      expect(reread).toHaveBeenCalledTimes(1);
      expect(clear).not.toHaveBeenCalled();
    }
  });

  it("没发出（NotSent）· 那台拒了 · 本侧抛的 ⇒ 不算不知道", () => {
    expect(unsure(hop("NotSent"))).toBe(false);
    expect(unsure(refused("bad_input"))).toBe(false);
    expect(unsure(new Error("x"))).toBe(false);
    expect(unsure(hop("Unknown"))).toBe(true);
  });

  it("别的失败 ⇒ 不是 stale · 不是 unsure · 那一句照说 · 不重读", async () => {
    const reread = vi.fn(async () => {});
    const end = await write(async () => {
      throw refused("bad_input");
    }, { reread });
    expect(end).toMatchObject({ ok: false, stale: false, unsure: false, said: "said bad_input" });
    expect(reread).not.toHaveBeenCalled();
    const js = await write(async () => {
      throw new Error("断了");
    });
    expect(js).toMatchObject({ ok: false, stale: false, unsure: false, said: "断了" });
  });
});
