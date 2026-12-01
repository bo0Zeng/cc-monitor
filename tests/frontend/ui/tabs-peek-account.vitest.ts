// 标签页的判据（vitest + jsdom，真 TabManager）：监控板 peek 的纯读派生 · tab 上账号徽章照会话那台写好的那一份。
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

import { TabManager } from "../../../src/frontend/ui/features/sessions/tabs";
import { liveFace } from "../../test-support/session-faces";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { appStore, putIn } from "../../../src/frontend/ui/app-store";
import type { SessionAccountReply } from "../../../src/frontend/ui/generated/accounts/SessionAccountReply";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { usageOf, makeTM, cardText } from "./tabs-rig";


// 「会话改动集聚合」那一组搬进文件末尾「会话事实」那组：改动文件集由后端出成品（口径 · 去重 · 近因序
//   住 `tests/backend/observe/recognize/facts_tests.rs`），前端这边只剩「成品 ⇒ 监控板 peek 的透传」。

describe("F91b TabManager.peekSession（监控板内容 peek 纯读派生）", () => {

  it("unknown sid → null", () => {
    const tm = makeTM();
    expect(tm.peekSession("nope")).toBeNull();
  });

  it("子运行照那台写好的三组摆（在跑 ++ 最近 ++ 更早）、头那一句照抄 summary；model / 改过的文件透传", () => {
    const tm = makeTM();
    const tab = tm.ensureTab("s1", "/proj", "/p/s1.jsonl", LOCAL);
    tab.usage = usageOf(1, "claude-opus-4-8");
    tab.touchedFiles.add("/proj/a.ts");
    tab.touchedFiles.add("/proj/b.ts");
    // 表序与三组序故意对不上：界面只照三组摆，不按状态另排。
    tm.onSessionRuns({
      sid: "s1",
      runs: [
        { run: "1", label: "done1", label_text: "done1", state: "done", status_text: "核心·完成" },
        { run: "2", label: "run1", label_text: "run1", state: "running", status_text: "核心·在跑" },
        { run: "3", label: "stop1", label_text: "stop1", state: "stopped", status_text: "核心·已中止" },
        { run: "4", label: "run2", label_text: "run2", state: "running", status_text: "核心·在跑" },
      ],
      ended: [],
      groups: { running: ["4", "2"], recent: ["3"], older: ["1"], peek: ["4", "2", "3", "1"] },
      summary: "核心·agent 9 · 2 在跑",
    });

    const p = tm.peekSession("s1");
    expect(p).not.toBeNull();
    expect(p!.model).toBe("claude-opus-4-8");
    expect(p!.recentFiles).toEqual(["/proj/a.ts", "/proj/b.ts"]);
    expect(p!.agents.map((a) => a.label)).toEqual(["run2", "run1", "stop1", "done1"]);
    expect(p!.agents.map((a) => a.status)).toEqual(["running", "running", "stopped", "done"]);
    expect(p!.summary).toBe("核心·agent 9 · 2 在跑");
    expect(p!.more).toBeNull();
  });

  it("peek 只装那台挑好的那几个、「+N」照抄那台写的；格子徽标照抄那台写的「在跑」那一句（界面不数）", () => {
    const tm = makeTM();
    tm.ensureTab("s3", "/proj", "/p/s3.jsonl", LOCAL);
    tm.onFace("s3", liveFace("working"));
    const ids = Array.from({ length: 10 }, (_, i) => String(i));
    tm.onSessionRuns({
      sid: "s3",
      runs: ids.map((id) => ({ run: id, label: `r${id}`, label_text: `r${id}`, state: Number(id) < 3 ? "running" : "done", status_text: "核心·态" })),
      ended: [],
      groups: {
        running: ["0", "1", "2"],
        recent: ["3", "4", "5", "6", "7"],
        older: ["8", "9"],
        running_text: "核心·在跑 · agent 5",
        peek: ["0", "1", "2", "3", "4", "5"],
        peek_more_text: "核心·另 4 个",
      },
      summary: "核心·agent 10 · 3 在跑",
    } as never);
    const p = tm.peekSession("s3")!;
    expect(p.agents.map((a) => a.label)).toEqual(["r0", "r1", "r2", "r3", "r4", "r5"]);
    expect(p.more).toBe("核心·另 4 个");
    expect(tm.snapshotSessions().find((x) => x.sessionId === "s3")?.running).toBe("核心·在跑 · agent 5");
  });

  it("无 usage / 无 agent / 无改文件 → 字段空但不报错", () => {
    const tm = makeTM();
    tm.ensureTab("s2", "/x", "/p/s2.jsonl", LOCAL);
    const p = tm.peekSession("s2");
    expect(p).toEqual({ model: null, recentFiles: [], filesHead: null, agents: [], summary: null, more: null });
  });

  // touchedFiles 近因序（peek `recentFiles` 尾部 = 最近改的）。近因序今天由后端排
  //   （`recognize/facts_tests.rs::the_three_facts_follow_the_moved_rules`），前端只保序透传 —— 那一条在文件末尾「〔STC〕会话事实」那组。
});


describe("account-ux U5 tab 徽章：照会话那台写好的那一份（`session-account`）", () => {
  let tm: TabManager;
  beforeEach(() => {
    vi.clearAllMocks();
    appStore.sessionAccount.__resetForTests(new Map());
    tm = makeTM();
  });
  const badge = (): HTMLElement | null =>
    document.body.querySelector<HTMLElement>(".tab-acct-badge");
  /** 那台写好的这条会话的号（夹具照线上形手写）。 */
  function said(sid: string, origin: string, p: Partial<SessionAccountReply>): void {
    const read: SessionAccountReply = {
      account: "b",
      name: "b",
      when: "now",
      from: null,
      accountLine: copyText("tabBar.hover.account", { name: "b" }),
      fromLine: null,
      usage: null,
      stale: false,
      hover: [[{ text: "b", tone: "plain" }]],
      sampled: null,
      differs: false,
      badge: null,
      ...p,
    };
    putIn(appStore.sessionAccount, sid, { origin, read });
  }
  const announce = (sid: string): void => {
    tm.createSkeletonTab(sid, "/w", "devbox", false, null);
    tm.onFace(sid, liveFace("working"));
  };

  it("★ 那台说与默认号不同 ⇒ 挂头像；此刻的实心、上次的幽灵；悬停那一句照那台写的", () => {
    announce("r1");
    expect(badge()?.style.display, "还没问回来 ⇒ 不挂").toBe("none");
    said("r1", "devbox", { differs: true, badge: { ghost: false, title: "账号 b（那台写的）" } });
    const el = badge();
    expect(el?.style.display).not.toBe("none");
    expect(el?.querySelector(".acct-avatar")).not.toBeNull();
    expect(el?.querySelector(".acct-avatar.ghost")).toBeNull();
    expect(el?.title).toBe("账号 b（那台写的）");
    said("r1", "devbox", { when: "last", differs: true, badge: { ghost: true, title: "账号 b（那台写的）" } });
    expect(badge()?.querySelector(".acct-avatar.ghost"), "上次的号 ⇒ 幽灵头像").not.toBeNull();
  });
  it("那台说一致（没有徽章）⇒ 不挂头像；悬停卡里照那台写的那一行、换来那一行", () => {
    announce("r1");
    said("r1", "devbox", { fromLine: "从 a 换过来（那台写的）" });
    expect(badge()?.style.display).toBe("none");
    expect(cardText(tm, "r1")).toContain(copyText("tabBar.hover.account", { name: "b" }));
    expect(cardText(tm, "r1")).toContain("从 a 换过来（那台写的）");
  });
  it("那一份是别的台的（sid 撞了）⇒ 不认", () => {
    announce("r1");
    said("r1", "nano", { differs: true, badge: { ghost: false, title: "x" } });
    expect(badge()?.style.display).toBe("none");
  });
});
