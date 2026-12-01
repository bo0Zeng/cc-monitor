/**
 * `ColdReads`：要过第一趟的 tab 又长了一行，轮次只给前台续读（后台的记一笔，切回前台停住时补一次）；会话事实前后台都续读
 * （tab 栏的分叉 `↳`、监控板每格的 context% 读它）。
 */
import { describe, it, expect } from "vitest";
import { ColdReads } from "../../../src/frontend/ui/features/sessions/tab-cold-reads";
import type { Tab } from "../../../src/frontend/ui/features/sessions/tab-model";
import type { TabStore } from "../../../src/frontend/ui/features/sessions/tab-store";

/** 一个只记问了几次的 tab（`ColdReads` 只碰这几格）。 */
function fakeTab(sid: string) {
  const asked = { facts: 0, turns: 0 };
  const tab = {
    sessionId: sid,
    parentPath: `/p/${sid}.jsonl`,
    facts: {
      needsFetch: false,
      revive: () => {},
      refresh: () => {
        asked.facts += 1;
        return Promise.resolve();
      },
    },
    turnFold: {
      refresh: () => {
        asked.turns += 1;
        return Promise.resolve();
      },
    },
  };
  return { tab: tab as unknown as Tab, asked };
}

/** 两个 tab：A 在前台、B 在后台，两个的第一趟都发过、落地了。 */
async function warmed() {
  const a = fakeTab("A");
  const b = fakeTab("B");
  const store = { activeId: "A", tabs: new Map([["A", a.tab], ["B", b.tab]]) };
  const cold = new ColdReads(store as unknown as TabStore);
  cold.toFront(a.tab);
  cold.toFront(b.tab);
  await Promise.resolve();
  for (const x of [a, b]) {
    x.asked.facts = 0;
    x.asked.turns = 0;
  }
  return { a, b, store, cold };
}

describe("ColdReads：长一行时的续读", () => {
  it("前台 tab 长一行 ⇒ 会话事实与轮次都续读", async () => {
    const { a, cold } = await warmed();
    cold.grew(a.tab);
    expect(a.asked).toEqual({ facts: 1, turns: 1 });
  });

  it("后台 tab 长一行 ⇒ 只续读会话事实，轮次一问不发", async () => {
    const { b, cold } = await warmed();
    for (let i = 0; i < 5; i++) cold.grew(b.tab);
    expect(b.asked.turns, "后台 tab 每长一行都续读了轮次").toBe(0);
    expect(b.asked.facts, "会话事实照旧续读（tab 栏与监控板要）").toBe(5);
  });

  it("批结束时的后台 tab（later）同样不续读轮次", async () => {
    const { b, cold } = await warmed();
    cold.later(b.tab);
    expect(b.asked.turns).toBe(0);
  });

  it("长过的后台 tab 切回前台停住 ⇒ 轮次补一次，再切回来不重复补", async () => {
    const { b, store, cold } = await warmed();
    cold.grew(b.tab);
    cold.grew(b.tab);
    store.activeId = "B";
    cold.toFront(b.tab, { stay: true });
    expect(b.asked.turns, "切回前台没补轮次").toBe(1);
    cold.toFront(b.tab, { stay: true });
    expect(b.asked.turns, "没再长也补了一次").toBe(1);
  });

  it("批结束时没长过的后台 tab（会话事实不欠）⇒ 不记一笔，切回前台不问轮次；长过的（欠着）⇒ 切回来补一次", async () => {
    const { a, b, store, cold } = await warmed();
    cold.later(b.tab);
    store.activeId = "B";
    cold.toFront(b.tab, { stay: true });
    expect(b.asked.turns, "批里没长过也补了轮次").toBe(0);
    (a.tab.facts as { needsFetch: boolean }).needsFetch = true;
    cold.later(a.tab);
    store.activeId = "A";
    cold.toFront(a.tab, { stay: true });
    expect(a.asked.turns, "批里长过的切回来没补轮次").toBe(1);
  });

  it("没长过的后台 tab 切回前台 ⇒ 不问轮次", async () => {
    const { b, store, cold } = await warmed();
    store.activeId = "B";
    cold.toFront(b.tab, { stay: true });
    expect(b.asked.turns).toBe(0);
  });
});
