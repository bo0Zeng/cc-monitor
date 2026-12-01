/**
 * 命令面板「切到会话」那一行的机器只看脸上那一枚（`SessionFace.machine`），不按来路（`origin`）分本机远端。
 * 夹具故意让来路与那一格对不上；线上类型的生成物这一树不重打，那一格用手写的夹具加上去。
 */
import { describe, expect, it } from "vitest";

import { sessionCommands } from "../../../src/frontend/ui/features/sessions/session-commands";
import type { Tab } from "../../../src/frontend/ui/features/sessions/tab-model";
import { LOCAL, type Machine } from "../../../src/frontend/ui/ipc/origin";
import { goldenFace } from "../../test-support/session-faces";

function tab(sid: string, origin: Machine, machine: string | null): Tab {
  const face = goldenFace("live-working-plain");
  return {
    sessionId: sid,
    title: `T-${sid}`,
    projectDir: `/w/${sid}`,
    origin,
    face: machine === null ? face : { ...face, machine },
    pending: [],
  } as unknown as Tab;
}

describe("命令面板会话行", () => {
  it("★ 脸带 ⇒ 那一行的机器是它、搜索词里有它；不带 ⇒ 没有（来路是远端也没有）", () => {
    const [far, here] = sessionCommands([tab("l", LOCAL, "far"), tab("r", "devbox", null)], () => {}, () => undefined);
    expect(far.session?.machine).toBe("far");
    expect(far.keywords).toContain("far");
    expect(here.session?.machine).toBeNull();
    expect(here.keywords).not.toContain("devbox");
  });
});
