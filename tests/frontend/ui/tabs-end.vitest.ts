// 标签页的判据（vitest + jsdom，真 TabManager）：结束 · 杀死会话：二次确认与交本机一项的 `sessions-batch`。
// 替身与夹具住 `tabs-rig-mocks.ts` · `tabs-rig.ts`（几份标签页判据共用）。

import { describe, it, expect, vi, beforeEach } from "vitest";

// 把重 / IPC 协作者换成空壳（替身住 `tabs-rig-mocks.ts`，几份标签页判据共用同一份）。
vi.mock("@tauri-apps/api/core", async () => (await import("./tabs-rig-mocks")).tauriCore());
vi.mock("@tauri-apps/plugin-opener", async () => (await import("./tabs-rig-mocks")).opener());
vi.mock("../../../src/frontend/ui/features/sessions/record/stream", async () => (await import("./tabs-rig-mocks")).stream());
vi.mock("../../../src/frontend/ui/features/sessions/record/record-timeline", async () => (await import("./tabs-rig-mocks")).recordTimeline());
vi.mock("../../../src/frontend/ui/features/sessions/record/branch-fold", async () => (await import("./tabs-rig-mocks")).branchFold());
vi.mock("../../../src/frontend/ui/features/sessions/record/render-stream-record", async () => (await import("./tabs-rig-mocks")).renderStreamRecord());
vi.mock("../../../src/frontend/ui/features/sessions/startup-perf", async () => (await import("./tabs-rig-mocks")).startupPerf());
vi.mock("../../../src/frontend/ui/features/sessions/record/cards", async () => (await import("./tabs-rig-mocks")).cards());
vi.mock("../../../src/frontend/ui/features/sessions/record/cards/subagent", async () => (await import("./tabs-rig-mocks")).subagent());
vi.mock("../../../src/frontend/ui/features/sessions/record/tasks-panel", async () => (await import("./tabs-rig-mocks")).tasksPanel());
vi.mock("../../../src/frontend/ui/kit/toast", async () => (await import("./tabs-rig-mocks")).toast());
vi.mock("../../../src/frontend/ui/features/sessions/launch/session-open", async (orig) => (await import("./tabs-rig-mocks")).sessionOpen(await orig<object>()));
vi.mock("../../../src/frontend/ui/features/sessions/launch/tab-batch-run", async (orig) => (await import("./tabs-rig-mocks")).tabBatchRun(await orig<object>()));
vi.mock("../../../src/frontend/ui/features/machines/backend-deploy", async () => (await import("./tabs-rig-mocks")).backendDeploy());
vi.mock("../../../src/frontend/ui/behavior", async () => (await import("./tabs-rig-mocks")).behavior());

import { failToast, toast as showActionFailureToast } from "../../../src/frontend/ui/kit/toast";
import { askSessions } from "../../../src/frontend/ui/features/sessions/launch/tab-batch-run";
import { TabManager } from "../../../src/frontend/ui/features/sessions/tabs";
import { answerAskDialog, askDialogText } from "../../test-support/ask-dialog-driver.ts";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { endConfirm } from "../../../src/frontend/ui/features/sessions/end-confirm";
import { home, makeTM } from "./tabs-rig";
import { ONE_DONE } from "./tabs-rig-mocks";



describe("auto-e2e F-E4 可注入 confirm seam（endSession：交本机一项的 sessions-batch，与批量同一条；那台那一项走 terminal-end）", () => {
  let tm: TabManager;
  beforeEach(() => {
    vi.clearAllMocks();
    tm = makeTM();
  });
  const microFlush = async (): Promise<void> => {
    await Promise.resolve();
    await Promise.resolve();
  };
  // 单个杀交本机一项的那一批（`sessions-batch`；那台按 sid 认出是哪个、过三道门）⇒ 这里数交了几发、交的是哪一项。
  const killCalls = (): unknown[] => vi.mocked(askSessions).mock.calls;

  it("endSession 默认（不传 opts）→ 弹应用内对话框；答之前不杀，答「取消」⇒ 不杀", async () => {
    const confirmSpy = vi.spyOn(window, "confirm");
    home(tm).actions.endSession("hostA", "s1", "cc-abc");
    await microFlush();
    expect(askDialogText(), "没弹应用内对话框").toContain(copyText("tabBatch.menu.stop", { n: 1 }));
    expect(killCalls(), "还没答就杀了").toHaveLength(0);
    await answerAskDialog(false);
    expect(killCalls()).toHaveLength(0);
    expect(confirmSpy, "还在用原生 window.confirm").not.toHaveBeenCalled();
    confirmSpy.mockRestore();
  });

  it("endSession 注入 confirm=()=>true → 不碰 window.confirm、交那台这一个 sid", async () => {
    const confirmSpy = vi.spyOn(window, "confirm");
    home(tm).actions.endSession("hostA", "s1", "cc-abc", { confirm: () => true });
    await microFlush();
    expect(confirmSpy).not.toHaveBeenCalled();
    expect(killCalls()).toHaveLength(1);
    expect(killCalls()[0]).toEqual(["stop", [{ machine: "hostA", sid: "s1" }]]);
    confirmSpy.mockRestore();
  });

  it("endSession 注入 confirm=()=>false → no-op，不 invoke", async () => {
    const confirmSpy = vi.spyOn(window, "confirm");
    home(tm).actions.endSession("hostA", "s1", "cc-abc", { confirm: () => false });
    await microFlush();
    expect(confirmSpy).not.toHaveBeenCalled();
    expect(killCalls()).toHaveLength(0);
    confirmSpy.mockRestore();
  });

  // 结束会话只一个确认框：单个交出去的就是多选 · 终端名单那一份，只列这一条的名字。
  it("★ endSession 的确认框 ＝ 结束会话那一个（endConfirm），列的是这一条的名字", async () => {
    const asked: unknown[] = [];
    home(tm).actions.endSession("hostA", "s1", "表格分页", {
      confirm: (m) => {
        asked.push(m);
        return false;
      },
    });
    await microFlush();
    expect(asked).toEqual([endConfirm(["表格分页"])]);
    expect(killCalls()).toHaveLength(0);
  });
});


describe("F79 杀死会话（二次确认 ＋ 交本机一项的 sessions-batch）", () => {
  beforeEach(() => vi.clearAllMocks());
  it("★ 二次确认通过 → 只发一发、发给本机后端那一批（一项带那台的机器名）；toast 照回包那一句（变已结束由会话流兜）", async () => {
    vi.mocked(askSessions).mockResolvedValueOnce(ONE_DONE as never);
    const tm = home(makeTM()).actions;
    tm.endSession("hostA", "s1", "cc-abc");
    await answerAskDialog(true);
    await new Promise((r) => setTimeout(r, 0));
    expect(vi.mocked(askSessions).mock.calls).toEqual([["stop", [{ machine: "hostA", sid: "s1" }]]]);
    expect(vi.mocked(showActionFailureToast).mock.calls.at(-1)?.[0]).toBe("S-已结束");
  });
  it("二次确认取消 → 不交", async () => {
    const tm = home(makeTM()).actions;
    tm.endSession("hostA", "s1", "cc-abc");
    await answerAskDialog(false);
    expect(askSessions).not.toHaveBeenCalled();
  });
  it("那台没杀、码是关卡 2 拒的（wrong_owner）⇒ 提示带「对齐后重试」，那一句照回包那一项", async () => {
    const one = { machine: "hostA", sid: "s1", outcome: "failed", why: "wrong_owner", said: "不是这一端起的", copyDetail: "x", title: "cc-abc", session: null };
    vi.mocked(askSessions).mockResolvedValueOnce({ ...ONE_DONE, results: [one], said: "S-没成", failed: true } as never);
    const tm = home(makeTM()).actions;
    tm.endSession("hostA", "s1", "cc-abc", { confirm: () => true });
    await new Promise((r) => setTimeout(r, 0));
    const [title, body] = vi.mocked(showActionFailureToast).mock.calls.at(-1)!;
    expect(title).toBe("S-没成");
    expect(body).toContain(copyText("resync.retry.hint"));
  });
  it("别的没成 ⇒ 照回包摆（那一句 · 逐条 · 复制详情）", async () => {
    vi.mocked(askSessions).mockResolvedValueOnce({ ...ONE_DONE, said: "S-没成", failed: true, lines: ["L"], copyDetail: "D" } as never);
    const tm = home(makeTM()).actions;
    tm.endSession("hostA", "s1", "cc-abc", { confirm: () => true });
    await new Promise((r) => setTimeout(r, 0));
    const [title, , opts] = vi.mocked(showActionFailureToast).mock.calls.at(-1)!;
    expect(title).toBe("S-没成");
    expect((opts as { detail?: string }).detail).toBe("D");
  });
  it("本机后端问不到 ⇒ 一条失败提示（点名那一条）", async () => {
    vi.mocked(askSessions).mockRejectedValueOnce(new Error("gone"));
    const tm = home(makeTM()).actions;
    tm.endSession("hostA", "s1", "cc-abc", { confirm: () => true });
    await new Promise((r) => setTimeout(r, 0));
    expect(vi.mocked(failToast).mock.calls.at(-1)?.[0]).toBe(copyText("tabSessionActions.kill.failed", { title: "cc-abc" }));
  });
});
