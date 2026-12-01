/**
 * tab 上的目录只照会话事实的 `cwdShown`（那台按自己家目录写好的 `~/…`）：`applyFacts` 落它、算进目录那一格的变化；事实里没给 ⇒ 不清。
 * 夹具只造结构（sid · 路径），不采会话正文。
 */
import { describe, it, expect } from "vitest";

import type { Tab } from "../../../src/frontend/ui/features/sessions/tab-model";
import { applyFacts } from "../../../src/frontend/ui/features/sessions/tab-session-facts";
import type { SessionFacts } from "../../../src/frontend/ui/features/sessions/session-reads";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { liveFace } from "../../test-support/session-faces";

function tab(sid: string, over: Partial<Tab> = {}): Tab {
  return {
    sessionId: sid, title: sid, background: false, bgName: null, label: null, projectDir: `/w/${sid}`, face: liveFace("working"), pinned: false, group: null,
    origin: LOCAL, activity: null, forkedLine: null, whereLine: null, unreadSaid: null, needs: null, backgroundWork: null, pending: [], lastSay: null, ...over,
  } as unknown as Tab;
}

describe("tab 上的目录", () => {
  const facts = (extra: Record<string, unknown>): SessionFacts =>
    ({ forkedFrom: null, touchedFiles: [], usage: null, projectDir: "/home/me/w", agent: null, writers: [], needs: null, pending: [], lastSay: null, background: null, retries: [], startedBy: null, children: [], startedByText: null, childrenText: null, ...extra }) as unknown as SessionFacts;
  const shownOf = (t: Tab): unknown => (t as unknown as { cwdShown: unknown }).cwdShown;

  it("★ `applyFacts` 落 `cwdShown`、算进目录那一格变化；事实里没给 ⇒ 不清 tab 上那一份", () => {
    const t = tab("a", { projectDir: "/home/me/w", cwdShown: null, touchedFiles: new Set() } as Partial<Tab>);
    expect(applyFacts(t, facts({ cwdShown: "~/w" })).projectDir).toBe(true);
    expect(shownOf(t)).toBe("~/w");
    expect(applyFacts(t, facts({})).projectDir).toBe(false);
    expect(shownOf(t)).toBe("~/w");
  });
});
