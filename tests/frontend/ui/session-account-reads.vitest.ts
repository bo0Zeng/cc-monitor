/**
 * `src/frontend/ui/features/accounts/session-account-reads.ts` 的判据：一台上几条会话的号问那台一次 `session-account`，入参照类型发，回包原样交出。
 * 回包形状由握手时的形状指纹管，这里不逐格验。
 */
import { describe, it, expect, vi, beforeEach } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));

import { invoke } from "@tauri-apps/api/core";
import { readSessionAccounts } from "../../../src/frontend/ui/features/accounts/session-account-reads";
import { chanArgsJson, chanReply, type ChanCallArgs } from "../../test-support/chan-fake";

const invokeMock = invoke as unknown as ReturnType<typeof vi.fn>;
const chanCalls = (): ChanCallArgs[] =>
  invokeMock.mock.calls.filter((c) => c[0] === "chan_call").map((c) => c[1] as ChanCallArgs);

beforeEach(() => {
  invokeMock.mockReset();
});

describe("session-account 问会话所在那台", () => {
  it("★ 远端 b 的几条会话 ⇒ 问 b 一次、只带那几个 sid；那台写好的几份原样交出", async () => {
    const reply = {
      account: "bob",
      name: "bob",
      when: "now",
      from: null,
      accountLine: "账号 bob",
      fromLine: null,
      usage: null,
      stale: false,
      hover: [[{ text: "bob", tone: "plain" }]],
      sampled: null,
      differs: false,
      badge: null,
    };
    const accounts = [
      { sid: "s1", product: reply },
      { sid: "s2", product: { ...reply, account: null } },
    ];
    invokeMock.mockImplementation(() => Promise.resolve(chanReply({ accounts })));
    expect(await readSessionAccounts("b", ["s1", "s2"])).toEqual(accounts);
    expect(chanCalls().map((a) => [a.origin, a.op, chanArgsJson(a)])).toEqual([["b", "session-account", { sids: ["s1", "s2"] }]]);
  });
});
