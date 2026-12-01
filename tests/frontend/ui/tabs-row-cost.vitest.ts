// 标签页的判据（vitest + jsdom，真 TabManager）：每行代价的现状基线（折叠层与时间线被调了几次）。
// 替身与夹具住 `tabs-rig-mocks.ts` · `tabs-rig.ts`（几份标签页判据共用）。

import { describe, it, expect, vi, beforeEach, afterEach } from "vitest";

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

import { TabManager } from "../../../src/frontend/ui/features/sessions/tabs";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { home, makeTM } from "./tabs-rig";
import { f15 } from "./tabs-rig-mocks";
import { liveFace } from "../../test-support/session-faces";


describe("F15 每行代价的现状基线", () => {
  let tm: TabManager;
  beforeEach(() => {
    vi.useFakeTimers();
    tm = makeTM();
    f15.cardsAdded = 0;
    f15.rebuildNow = 0;
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  const line = (sid: string, seq: number) => ({
    session_id: sid,
    cwd: "/w",
    path: `/w/${sid}.jsonl`,
    seq,
    record: { t: "reply", id: `u-${seq}`, timestamp: "2026-08-06T00:00:00Z" },
  });

  it("★ live 每来一行建了卡，折叠层就听一次「有新卡」（帧末合批在它里面）", () => {
    tm.ensureTab("s1", "/w", "/w/s1.jsonl", LOCAL);
    for (let i = 1; i <= 5; i++) tm.onLine(line("s1", i) as never);
    expect(
      f15.cardsAdded,
      "喂 5 行、折叠层听到的次数变了（该是 5）。0 ⇒ 多半是 `renderContentRecord` 的 mock 又退回空壳（`inserted` 恒假）。",
    ).toBe(5);
  });

  it("★ 会话流的 branch 格 ⇒ 那个 tab 的折叠层按整份清单重折；没有那个 tab ⇒ 不收", () => {
    tm.ensureTab("s1", "/w", "/w/s1.jsonl", LOCAL);
    f15.setList.length = 0;
    tm.onSessionBranch({ sid: "s1", off: ["u-2", "u-3"], runs: [{ at: 0, n: 2, said: "×2" }] });
    tm.onSessionBranch({ sid: "nope", off: ["x"], runs: [{ at: 0, n: 1, said: "×1" }] });
    expect(f15.setList).toEqual([["u-2", "u-3"]]);
  });

  it("★ 未读一格一格来，tab bar 帧内不刷、帧末刷一次", () => {
    tm.ensureTab("front", "/w", "/w/front.jsonl", LOCAL);
    tm.ensureTab("bg", "/w", "/w/bg.jsonl", LOCAL);
    tm.switchTo("front");
    let refreshes = 0;
    const inner = tm as unknown as { refreshTabBar: () => void };
    const real = inner.refreshTabBar.bind(inner);
    inner.refreshTabBar = () => {
      refreshes++;
      real();
    };
    for (let i = 1; i <= 4; i++) tm.onSessionUnread(LOCAL, "bg", String(i));
    // ★ 合批之后：**帧内一次都不刷**。
    expect(refreshes, `未读连来 4 格，帧内就刷了 ${refreshes} 次 tab bar —— 又变回逐格整刷了。`).toBe(0);
    expect(home(tm).store.tabs.get("bg")!.unreadSaid, "最后那一格没落上").toBe("4");
    vi.advanceTimersByTime(50);
    expect(
      refreshes,
      `帧末刷了 ${refreshes} 次（该是 1）。0 = 合批变成了「永远不刷」，徽标永远不更新；` +
        ">1 = 排一次位没生效。",
    ).toBe(1);
  });

  it("★ 脸一张一张来（两个会话、各换几态），tab bar 帧内不刷、帧末刷一次", () => {
    tm.ensureTab("a", "/w", "/w/a.jsonl", LOCAL);
    tm.ensureTab("b", "/w", "/w/b.jsonl", LOCAL);
    vi.advanceTimersByTime(50);
    let refreshes = 0;
    const inner = tm as unknown as { refreshTabBar: () => void };
    const real = inner.refreshTabBar.bind(inner);
    inner.refreshTabBar = () => {
      refreshes++;
      real();
    };
    for (const act of ["idle", "working", "needs_you"] as const) {
      tm.onFace("a", liveFace(act, true));
      tm.onFace("b", liveFace(act, true));
    }
    expect(refreshes, `一帧里来了 6 张不同的脸，帧内就整刷了 ${refreshes} 次 tab bar —— 又变回逐张整刷了。`).toBe(0);
    expect(home(tm).store.tabs.get("b")!.face?.dot, "最后那一张没落上").toBe(liveFace("needs_you", true).dot);
    vi.advanceTimersByTime(50);
    expect(refreshes, `帧末刷了 ${refreshes} 次（该是 1）`).toBe(1);
  });

  it("★ 窗口藏着（rAF 不来）：推来的脸照样在兜底时限里刷一次栏（窗口标题 · 需手动跟着脸走），rAF 迟到了也不再刷第二次", () => {
    tm.ensureTab("h", "/w", "/w/h.jsonl", LOCAL);
    vi.advanceTimersByTime(50);
    let refreshes = 0;
    const inner = tm as unknown as { refreshTabBar: () => void };
    const real = inner.refreshTabBar.bind(inner);
    inner.refreshTabBar = () => {
      refreshes++;
      real();
    };
    const frames: FrameRequestCallback[] = [];
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => frames.push(cb));
    try {
      tm.onFace("h", liveFace("needs_you", true));
      vi.advanceTimersByTime(1000);
      expect(refreshes, "窗口藏着时 rAF 停着，栏（连带标题）一直没刷").toBe(1);
      for (const cb of frames) cb(0);
      expect(refreshes, "rAF 迟到了又刷一次").toBe(1);
    } finally {
      vi.unstubAllGlobals();
    }
  });
});
