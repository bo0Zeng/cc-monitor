/**
 * 「端口转发 3 条进本机后端（帧命令，界面 `call(<local>)`；后端不在按 D11 明说）」。
 *
 * | 性质 | 判据 |
 * |---|---|
 * | 后端真出的转发清单照原样交到调用方 —— 同一份金样，后端 `dial_forwards_tests::a_failed_ack_never_enters_the_ledger_and_stop_drops_the_link` 写它（回包形状由握手时的形状指纹管，这里不逐格判） | 「金样」 |
 * | 三问都问 `<local>`、对的帧命令、对的请求体；本机后端不在 ⇒ 抛（不当成「没有转发」） | 「请求」 |
 */
import { describe, it, expect, vi, beforeEach } from "vitest";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

import { invoke } from "@tauri-apps/api/core";
import { listForwards, startForward, stopForward } from "../../../src/frontend/ui/features/machines/port-forward-reads";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { REPO_ROOT } from "../../test-support/repo-root";
import { chanArgsJson, chanReply, NO_CHANNEL, type ChanCallArgs } from "../../test-support/chan-fake";

const invokeMock = invoke as unknown as ReturnType<typeof vi.fn>;
const golden = JSON.parse(
  readFileSync(resolve(REPO_ROOT, "tests/__fixtures__/forward-list.golden.json"), "utf8"),
) as { forwards: Record<string, unknown>[] };

beforeEach(() => {
  invokeMock.mockReset();
});

describe("金样：后端出的转发清单，原样交到调用方", () => {
  it("照收", async () => {
    invokeMock.mockResolvedValue(chanReply(golden));
    expect(await listForwards()).toEqual([
      { id: "fwd-1", origin: "dev", localPort: 15432, remoteHost: "localhost", remotePort: 5432, state: "running", said: "dev · 127.0.0.1:15432 → localhost:5432 · 连接 2" },
    ]);
  });
});

describe("请求", () => {
  it("三问都问本机那台、对的帧命令与请求体", async () => {
    const seen: { op: string; origin: string; body: unknown }[] = [];
    invokeMock.mockImplementation((cmd: string, args: ChanCallArgs) => {
      expect(cmd).toBe("chan_call");
      seen.push({ op: args.op, origin: args.origin, body: chanArgsJson(args) });
      return Promise.resolve(chanReply(args.op === "forward-list" ? golden : { id: "fwd-1" }));
    });
    expect(await startForward({ origin: "dev", localPort: "15432", remoteHost: "localhost", remotePort: "5432" })).toBe("fwd-1");
    await stopForward("fwd-1");
    expect(await listForwards()).toHaveLength(1);
    expect(seen).toEqual([
      { op: "forward-start", origin: LOCAL, body: { origin: "dev", localPort: "15432", remoteHost: "localhost", remotePort: "5432" } },
      { op: "forward-stop", origin: LOCAL, body: { id: "fwd-1" } },
      { op: "forward-list", origin: LOCAL, body: {} },
    ]);
  });
  it("本机后端不在 ⇒ 抛（不是空清单）", async () => {
    invokeMock.mockRejectedValue(NO_CHANNEL);
    await expect(listForwards()).rejects.toThrow();
  });
});
