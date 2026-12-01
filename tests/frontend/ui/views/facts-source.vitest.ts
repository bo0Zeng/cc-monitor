/**
 * 会话事实的数据源（`views/facts-source.ts`）：失败上限怎么数、放弃之后什么时候再要。
 * - 停留那一下的再问（切进来停住了）瞬时失败不算进上限：它不是「又有了新东西」，只是再看一眼。
 * - 瞬时失败到上限放弃之后，这条会话的事实一变（`revive`）就清零重问；对面不认这条命令（结构性）放弃的不清。
 */
import { beforeEach, describe, expect, it, vi } from "vitest";

const reads = vi.hoisted(() => ({ next: [] as unknown[], calls: 0 }));

vi.mock("../../../../src/frontend/ui/features/sessions/session-reads", () => ({
  readSessionFacts: async () => {
    reads.calls++;
    return reads.next.shift() ?? { available: false, failure: "transport", reason: "断了" };
  },
}));

import { FactsSource } from "../../../../src/frontend/ui/features/sessions/views/facts-source";
import { MAX_TRANSIENT_FAILURES } from "../../../../src/frontend/ui/features/sessions/record/views/outline-source";

const where = () => ({ origin: { kind: "local" } as never, jsonlPath: "/r/s.jsonl" });
const sink = { facts: () => {}, availability: () => {} };
const transient = { available: false, failure: "transport", reason: "断了" };
const structural = { available: false, failure: "oldBackend", reason: "对面不认" };

describe("FactsSource 失败上限", () => {
  beforeEach(() => {
    reads.next = [];
    reads.calls = 0;
  });

  it("停留那一下的再问失败几次都不放弃", async () => {
    const f = new FactsSource(where, sink);
    for (let i = 0; i < MAX_TRANSIENT_FAILURES + 2; i++) {
      reads.next.push(transient);
      await f.refresh({ stay: true });
    }
    expect(f.needsFetch).toBe(true);
    reads.next.push(transient);
    await f.refresh();
    expect(reads.calls).toBe(MAX_TRANSIENT_FAILURES + 3);
  });

  it("瞬时失败到上限放弃之后，事实一变就清零重问", async () => {
    const f = new FactsSource(where, sink);
    for (let i = 0; i < MAX_TRANSIENT_FAILURES; i++) {
      reads.next.push(transient);
      await f.refresh();
    }
    expect(f.needsFetch).toBe(false);
    f.revive();
    expect(f.needsFetch).toBe(true);
    // 清零了：又能失败满上限才放弃。
    for (let i = 0; i < MAX_TRANSIENT_FAILURES - 1; i++) {
      reads.next.push(transient);
      await f.refresh();
    }
    expect(f.needsFetch).toBe(true);
  });

  it("对面不认这条命令放弃的，事实变了也不再要", async () => {
    const f = new FactsSource(where, sink);
    reads.next.push(structural);
    await f.refresh();
    expect(f.needsFetch).toBe(false);
    f.revive();
    expect(f.needsFetch).toBe(false);
  });
});
