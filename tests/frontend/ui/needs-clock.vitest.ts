/**
 * 需手动浮层会话那一行的第二行：那台写好的会走的那一句（`sessions-needs` 会话那一项的 `clock.text`，`{dur}` 空位），
 * 已等只算「此刻 − needs.sinceMs」：起点已是本机的（别台那一份本机后端收下就换好，`cmd_wire::frame::received_needs`），界面不另换；
 * 没有那一句 · 说不出起点 ⇒ 照抄 `needs.text`。在不在标签页里一样。
 *
 * 夹具只造结构（占位句子），不采真正文。
 */
import { describe, it, expect } from "vitest";
import { waitingNow } from "../../../src/frontend/ui/features/sessions/asks/needs-panel";
import { fmtDur } from "../../../src/frontend/ui/duration-format";
import type { NeedsRow } from "../../../src/frontend/ui/generated/sessions/NeedsRow";

const NOW = 1_000_000;

function row(sinceMs: number | null): NeedsRow {
  return { needs: { text: "核心·种类", sinceMs } } as unknown as NeedsRow;
}

const CLOCK = { text: "核心·t {dur}", head: "核心·h {dur}" };

describe("需手动浮层那一行会走的那一句", () => {
  it("照那台写好的那一句填：起点是本机的，已等 ＝ 此刻 − 起点；过 60 s 多 1m", () => {
    const b = { session: row(NOW - 12_000), clock: CLOCK };
    expect(waitingNow(b, NOW)).toBe(`核心·t ${fmtDur(12)}`);
    expect(waitingNow(b, NOW + 60_000)).toBe(`核心·t ${fmtDur(72)}`);
  });

  it("没有那一句 · 说不出起点 ⇒ 照抄那台写的种类那一句", () => {
    expect(waitingNow({ session: row(null), clock: CLOCK }, NOW + 60_000)).toBe("核心·种类");
    expect(waitingNow({ session: row(NOW), clock: null }, NOW + 60_000)).toBe("核心·种类");
  });
});
