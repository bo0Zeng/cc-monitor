/**
 * 任务面板按 origin 问那台机器的后端。
 *
 * 三件事：① 调用带着 origin（本机逐字 `LOCAL`）· 问失败交 `null`、不抛（不当成「没有任务」）·
 * ② 面板被切到 / 抽屉开到那一刻叫宿主交进来的 `ask(sid)` 一次（面板自己不发，本机远端同一条路）·
 * ③ 同一个会话又交来一份 ⇒ 照它画、不再叫。问与落账（一次一问 · 失败不盖）在 TabManager 那一路（`tasks-refresh-flight`）。
 * 夹具只造结构（占位字段），不采任何真会话正文。
 */
import { describe, it, expect, vi, beforeEach } from "vitest";

// 任务快照走通道（`chan.call(origin, "tasks-list", {sid})`，后端出成品 `{tasks, chip, hint}`）。
//   替身翻译层：那一发 `chan.call` 按 `{origin, sessionId}` 交给 `getSessionTasks`、把它答的数组包成成品（{@link listOf}）——
//   下面各条断言因此数得到**真发出去**的那一发。
const getSessionTasks = vi.fn();
const chanOps: string[] = [];
vi.mock("../../../src/comms/inward/chan", () => ({
  chan: {
    call: async (origin: string, op: string, body: Uint8Array, budget: { until: number }) => {
      chanOps.push(op);
      if (typeof budget?.until !== "number") throw new Error("没给期限");
      const args = JSON.parse(new TextDecoder().decode(body)) as { sid: string };
      const tasks = await getSessionTasks({ origin, sessionId: args.sid });
      return new TextEncoder().encode(JSON.stringify(listOf(tasks)));
    },
  },
}));

import { NO_TASKS, TasksPanel, fetchSessionTasks } from "../../../src/frontend/ui/features/sessions/record/tasks-panel";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import type { TaskEntry } from "../../../src/frontend/ui/features/sessions/record/tasks-panel";
import type { TasksList } from "../../../src/frontend/ui/generated/sessions/TasksList";
import type { TaskStatus } from "../../../src/frontend/ui/generated/sessions/TaskStatus";

function task(id: string, status: TaskStatus = "pending"): TaskEntry {
  return { id, subject: `s${id}`, status, statusText: status, blocks: [] };
}

/** 后端那一份成品的替身：chip 只造一句带总数的占位（下面按「/总数」认是哪一次的快照）。 */
function listOf(tasks: TaskEntry[]): TasksList {
  return { tasks, chip: tasks.length > 0 ? `枚 /${tasks.length}` : "", hint: "" };
}

beforeEach(() => {
  getSessionTasks.mockReset();
  chanOps.length = 0;
});

describe("LOC1a：任务快照经通道问 `tasks-list`", () => {
  it("发的是 `tasks-list`，不是别的操作名；回包按类型用（形状由握手指纹管，这里不逐格验）", async () => {
    getSessionTasks.mockResolvedValue([task("1")]);
    expect(await fetchSessionTasks("s1", "devbox")).toEqual(listOf([task("1")]));
    expect(chanOps).toEqual(["tasks-list"]);
  });
});

describe("RM1b：调用带着 origin", () => {
  it("本机 tab ⇒ 逐字送 LOCAL；远端 ⇒ 送那台的名字", async () => {
    getSessionTasks.mockResolvedValue([task("1")]);
    await fetchSessionTasks("sid-local", LOCAL);
    await fetchSessionTasks("sid-remote", "devbox");
    expect(getSessionTasks.mock.calls.map((c) => c[0])).toEqual([
      { origin: LOCAL, sessionId: "sid-local" },
      { origin: "devbox", sessionId: "sid-remote" },
    ]);
  });

  it("★ 失败 ⇒ 交 `null`（没问成，不是「没有任务」），不抛", async () => {
    getSessionTasks.mockRejectedValue("远端 [devbox] 的后端还不认 `tasks-list`");
    expect(await fetchSessionTasks("sid-x", "devbox")).toBeNull();
  });
});

describe("R5：被切到 · 抽屉开到那一刻叫宿主问一次，面板自己不发", () => {
  it("★ 切到一个会话 ⇒ 叫 `ask` 一次、面板不自己发；同一个会话又交来一份 ⇒ 照它画、不再叫", () => {
    const p = new TasksPanel();
    const ask = vi.fn();
    p.ask = ask;
    p.setSession("r1", NO_TASKS);
    expect(ask.mock.calls).toEqual([["r1"]]);
    p.setSession("l1", listOf([task("9")]));
    expect(ask.mock.calls).toEqual([["r1"], ["l1"]]);
    p.setSession("l1", listOf([task("9"), task("8")]));
    expect(ask, "同一个会话又交来一份就又去问了一次").toHaveBeenCalledTimes(2);
    expect(p.summaryElement.textContent).toContain("/2");
    expect(chanOps, "面板自己发了一问（另一条路、另一份事实）").toEqual([]);
  });

  it("★ 抽屉开到任务页那一刻叫 `ask` 一次；没有当前会话 ⇒ 不叫", () => {
    const p = new TasksPanel();
    const ask = vi.fn();
    p.ask = ask;
    p.setVisible(true);
    expect(ask).not.toHaveBeenCalled();
    p.setVisible(false);
    p.setSession("r2", listOf([task("1")]));
    ask.mockClear();
    p.setVisible(true);
    expect(ask.mock.calls).toEqual([["r2"]]);
  });
});

describe("重画不丢焦点（kit place）", () => {
  it("★ 焦点在某一行上，推来的新快照换了次序 ⇒ 还是那个节点、焦点还在它上", () => {
    const p = new TasksPanel();
    document.body.replaceChildren(p.pageElement);
    p.setSession("lf", listOf([task("1"), task("2"), task("3")]));
    const row = p.pageElement.querySelector<HTMLElement>('[data-task-id="2"]')!;
    row.tabIndex = 0;
    row.focus();
    p.setSession("lf", listOf([task("3"), task("1"), task("2", "completed")]));
    expect(p.pageElement.querySelector('[data-task-id="2"]')).toBe(row);
    expect(document.activeElement).toBe(row);
  });
});
