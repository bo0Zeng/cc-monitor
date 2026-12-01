/**
 * 任务清单的重问（`TabManager.refreshTasks`，含 all）与建 tab 那一问：同一（台 · 会话）一次只在飞一问，在飞时再要只补一趟；
 * 补之前那个会话的 tab 关了 ⇒ 不补。那台答得慢、`changed/tasks` 推得密也不堆。期望手写。
 */
import { describe, expect, it, vi } from "vitest";
import { owned } from "../../test-support/owned-tab-manager.ts";
import { announced, goldenFace } from "../../test-support/session-faces";

/** 替身那台：每一问压住，`release` 才回。 */
const there = vi.hoisted(() => ({ asked: [] as string[], held: [] as Array<() => void>, reply: { tasks: [] } as unknown }));

vi.mock("@tauri-apps/api/core", async () => {
  const rig = await import("../../test-support/session-viewer-rig");
  const { withSessionReads } = await import("../../test-support/chan-fake");
  return {
    invoke: vi.fn(
      withSessionReads(async (cmd: string, args: Record<string, unknown>) =>
        cmd === "list_user_inputs" ? rig.answerListUserInputs(args as { fromOffset: number }) : undefined,
      ),
    ),
  };
});
vi.mock("@tauri-apps/plugin-opener", () => ({ openPath: vi.fn().mockResolvedValue(undefined) }));
vi.mock("../../../src/frontend/ui/features/sessions/record/tasks-panel", () => ({
  fetchSessionTasks: vi.fn(async (sid: string, origin: string) => {
    there.asked.push(`${origin} ${sid}`);
    await new Promise<void>((r) => there.held.push(r));
    return there.reply;
  }),
}));
vi.mock("../../../src/frontend/ui/behavior", () => ({
  getBehavior: vi.fn().mockResolvedValue({ resumeCommand: "cct" }),
}));
vi.mock("../../../src/frontend/ui/fork-flow", () => ({ runForkFlow: vi.fn().mockResolvedValue(undefined) }));

import { TabManager } from "../../../src/frontend/ui/features/sessions/tabs";
import { installViewerRig } from "../../test-support/session-viewer-rig";

const flush = () => new Promise((r) => setTimeout(r, 0));
async function release(): Promise<void> {
  for (const r of there.held.splice(0)) r();
  await flush();
  await flush();
}

/** 任务面板的替身：记下交进来的每一份；`ask` 由 TabManager 构造时接上。 */
function fakePanel() {
  return { setSession: vi.fn(), ask: undefined as ((sid: string) => void) | undefined };
}

function rig(panel?: ReturnType<typeof fakePanel>): TabManager {
  installViewerRig();
  const barEl = document.createElement("div");
  const streamRootEl = document.createElement("div");
  document.body.replaceChildren(barEl, streamRootEl);
  return owned(announced(new TabManager(barEl, streamRootEl, undefined, panel as never)));
}

describe("任务面板现问也走这一口，问失败不落账", () => {
  it("★ 面板叫 `ask` ⇒ 经同一个一次一问的口子问那台，回来先落账再交面板；问失败 ⇒ 账上与面板上照旧（不盖成空列表）", async () => {
    there.asked.length = 0;
    there.held.length = 0;
    const panel = fakePanel();
    const tm = rig(panel);
    expect(panel.ask, "TabManager 没给面板接上问的那一口").toBeTypeOf("function");
    const got = { tasks: [{ id: "1" }], chip: "c", hint: "h" };
    there.reply = got;
    tm.ensureTab("p1", "/p", "/p/p1.jsonl", "box-p");
    await flush();
    await release();
    const store = (tm as unknown as { store: { tasksBySid: Map<string, unknown> } }).store;
    expect(store.tasksBySid.get("p1")).toBe(got);
    expect(panel.setSession).toHaveBeenLastCalledWith("p1", got);
    there.asked.length = 0;
    panel.ask!("p1");
    expect(there.asked).toEqual(["box-p p1"]);
    panel.setSession.mockClear();
    there.reply = null;
    await release();
    expect(store.tasksBySid.get("p1"), "问失败把账上那一份盖掉了").toBe(got);
    expect(panel.setSession, "问失败也交了面板一份").not.toHaveBeenCalled();
    there.reply = { tasks: [] };
    there.asked.length = 0;
  });

  it("★ 一问在飞时帧里带来了新的一份 ⇒ 那一问回来的旧的不盖它（账上与面板上都留新的）", async () => {
    there.asked.length = 0;
    there.held.length = 0;
    const panel = fakePanel();
    const tm = rig(panel);
    there.reply = { tasks: [{ id: "old" }], chip: "", hint: "" };
    tm.ensureTab("q1", "/p", "/p/q1.jsonl", "box-q");
    await flush();
    const fresh = { tasks: [{ id: "new" }], chip: "", hint: "" };
    tm.updateTasks("q1", fresh as never);
    panel.setSession.mockClear();
    await release();
    const store = (tm as unknown as { store: { tasksBySid: Map<string, unknown> } }).store;
    expect(store.tasksBySid.get("q1"), "在飞那一问回来盖掉了新推来的一份").toBe(fresh);
    expect(panel.setSession).not.toHaveBeenCalledWith("q1", there.reply);
    there.reply = { tasks: [] };
    there.asked.length = 0;
  });
});

describe("任务清单推得密时同一会话不堆", () => {
  it("★ 回包压住、refreshTasks(all) 连叫 5 次 ⇒ 每会话 1 问在飞（建 tab 那一问算在内）；放回 ⇒ 恰补 1 问；补之前关掉 tab 的不补", async () => {
    const tm = rig();
    tm.ensureTab("t1", "/p", "/p/t1.jsonl", "box-t");
    tm.ensureTab("t2", "/p", "/p/t2.jsonl", "box-t");
    tm.ensureTab("t3", "/p", "/p/t3.jsonl", "box-t");
    await flush();
    expect(there.asked.sort()).toEqual(["box-t t1", "box-t t2", "box-t t3"]);
    there.asked.length = 0;
    for (let i = 0; i < 5; i++) tm.refreshTasks("box-t", [], true);
    tm.refreshTasks("box-t", ["t1"], false);
    await flush();
    expect(there.asked).toEqual([]);
    // 关得掉的只有已结束的那张脸（在跑的不许关）：先让它结束、再关。
    tm.tabOf("t3")!.face = goldenFace("ended");
    tm.closeTab("t3");
    expect(tm.tabOf("t3")).toBeNull();
    await release();
    expect(there.asked.sort()).toEqual(["box-t t1", "box-t t2"]);
    there.asked.length = 0;
    await release();
    expect(there.asked).toEqual([]);
  });
});
