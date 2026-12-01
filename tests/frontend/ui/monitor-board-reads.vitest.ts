// 监控板读口：只问本机后端 `monitor-board`、请求体是这一窗列着的那几条；回包原样交；问不到 ⇒ 抛（不当成空板）。
import { describe, it, expect, vi, beforeEach } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

import { invoke } from "@tauri-apps/api/core";
import { readMonitorBoard } from "../../../src/frontend/ui/features/sessions/monitor-board-reads";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { chanArgsJson, chanReply, NO_CHANNEL, type ChanCallArgs } from "../../test-support/chan-fake";

const invokeMock = invoke as unknown as ReturnType<typeof vi.fn>;

beforeEach(() => invokeMock.mockReset());

describe("监控板读口", () => {
  it("只问本机后端一次 `monitor-board`，带这一窗列着的那几条；回包原样交", async () => {
    const board = { summary: "两台 · 三条", groups: [] };
    const seen: { op: string; origin: string; body: unknown }[] = [];
    invokeMock.mockImplementation((cmd: string, args: ChanCallArgs) => {
      if (cmd === "chan_call") seen.push({ op: args.op, origin: args.origin, body: chanArgsJson(args) });
      return Promise.resolve(chanReply(board));
    });
    const asks = [
      { machine: LOCAL, sid: "s1" },
      { machine: "dev", sid: "s2" },
    ];
    expect(await readMonitorBoard(asks)).toEqual(board);
    expect(seen).toEqual([{ op: "monitor-board", origin: LOCAL, body: { sessions: asks } }]);
  });

  it("本机后端不在 ⇒ 抛（不是空板）", async () => {
    invokeMock.mockImplementation((cmd: string) => (cmd === "chan_call" ? Promise.reject(NO_CHANNEL) : Promise.resolve(undefined)));
    await expect(readMonitorBoard([{ machine: LOCAL, sid: "s1" }])).rejects.toBeDefined();
  });
});
