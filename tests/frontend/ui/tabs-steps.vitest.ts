// 标签页的判据（vitest + jsdom，真 TabManager）：过程里还没结果的那几步 · agent 来话的事件条 · 新出现的一行淡入。
// 替身与夹具住 `tabs-rig-mocks.ts` · `tabs-rig.ts`（几份标签页判据共用）。

import { describe, it, expect, vi } from "vitest";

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

import { fmtDur } from "../../../src/frontend/ui/duration-format";
import { stepOf } from "../../../src/frontend/ui/features/sessions/session-face";
import { type Tab } from "../../../src/frontend/ui/features/sessions/tabs";
import { liveFace } from "../../test-support/session-faces";
import { buildStepLine, settleStepLine } from "../../../src/frontend/ui/features/sessions/record/cards/step-line";
import { tabRenderContext } from "../../../src/frontend/ui/features/sessions/tab-stream-view";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { home, makeTM } from "./tabs-rig";
import type { Needs } from "../../../src/frontend/ui/features/sessions/session-reads";


/**
 * ★★ ↗ 在 Windows · Linux 以外**别装得能用**。
 *
 * macOS 上 ↗ 的最后一跳在 Rust 侧是恒失败的桩 ⇒ 那颗按钮每点必败。门住 `terminal-front.ts`；`unknown` 照常显示（读不到壳那一份时的样子 `UNKNOWN_HOST`）。
 */
describe("过程里还没结果的那几步照会话事实画（后端 pending[].state · needs.call）", () => {
  it("★ 事实说 b1 在等批准 ⇒ 等你批准；b2 在跑 ⇒ 在跑；换过来照换；事实里已经没有的那一步 ⇒ 状态不明；结果到了的那一步不动", () => {
    const tm = makeTM();
    tm.ensureTab("l1", "/w", "p", LOCAL);
    const tab = home(tm).store.tabs.get("l1")!;
    const step = (id: string): HTMLElement => {
      const line = buildStepLine("Bash", { tool: "Bash", arg: id, known: true } as never, id);
      tab.streamEl.appendChild(line);
      return line;
    };
    const [b1, b2] = [step("b1"), step("b2")];
    tm.onFace("l1", liveFace("needs_you")); // 「等批准」那几个字照脸上在等的那一份（`needsOf`）
    expect([b1.dataset.state, b2.dataset.state], "事实到之前不画").toEqual(["pending", "pending"]);
    const call = (id: string, state: "running" | "awaiting" | "unclear", why: "noWriter" | "untracked" | null = null) => ({ id, name: "Bash", what: id, at: null, atMs: null, state, why, text: state === "unclear" ? "U" : null, whyText: why === null ? null : `W:${why}` });
    const paint = (pending: Tab["pending"], needs: Needs | null): void => {
      tab.pending = pending;
      tab.face = needs ? { ...liveFace("needs_you"), needs, clock: { text: "核心·等 · {dur}", from: Date.now() - 125_000 } } : liveFace("needs_you");
      (home(tm).view as unknown as { paintStepWaits(t: Tab): void }).paintStepWaits(tab); // 流里补画住流视图（8a ④）
    };
    const approve = (c: string) => ({ kind: "approve" as const, tool: "Bash", call: c, what: c, text: copyText("beSession.needs.approve"), head: "h", headCode: c, tone: "need" as const, rank: 1, sinceMs: null, ask: null, manualText: null });
    paint([call("b1", "awaiting"), call("b2", "running")], approve("b1"));
    expect([b1.dataset.state, b2.dataset.state]).toEqual(["awaiting", "running"]);
    expect(b1.querySelector(".step-right")?.textContent, "右侧已等多久").toBe(fmtDur(125));
    paint([call("b1", "running"), call("b2", "awaiting")], approve("b2"));
    expect([b1.dataset.state, b2.dataset.state]).toEqual(["running", "awaiting"]);
    paint([call("b2", "unclear", "noWriter")], null);
    expect([b1.dataset.state, b2.dataset.state]).toEqual(["unclear", "unclear"]);
    expect(b2.querySelector<HTMLElement>(".step-right")?.title, "悬停照后端写好的那一句").toBe("W:noWriter");
    settleStepLine(b1, undefined, { ok: true } as never, false);
    paint([call("b1", "running")], null);
    expect(b1.dataset.state, "结果到了的不动").toBe("ok");
  });

  const pend = (id: string, state: "running" | "awaiting" | "unclear") => ({ id, name: "Bash", what: id, at: null, atMs: null, state, why: null, text: null, whyText: null });

  it("★ 某一步此刻怎样只经 session-face 那一道门（同 `needsOf`）：事实说在等、脸说不在等 ⇒ 不作数；脸说在等 ⇒ 照事实；别的状态照事实", () => {
    const tm = makeTM();
    const tab = tm.ensureTab("g1", "/w", "p", LOCAL);
    tab.pending = [pend("c1", "awaiting"), pend("c2", "running")];
    tm.onFace("g1", liveFace("working"));
    expect([stepOf(tab, "c1"), stepOf(tab, "c2")?.state, stepOf(tab, "zz")], "脸说在跑：在等那一步不作数，在跑照事实，事实里没有 ⇒ null").toEqual([null, "running", null]);
    tm.onFace("g1", liveFace("needs_you"));
    expect(stepOf(tab, "c1")?.state, "脸说在等 ⇒ 照事实").toBe("awaiting");
  });

  it("★ 脸在等哪一步决定事实里别的「在等」作不作数：在等它前面的 ⇒ 它排着、作数；在等它后面的 · 事实里还没有的那步 ⇒ 它已答过、不作数；说不出哪步 ⇒ 作数", () => {
    const tm = makeTM();
    const tab = tm.ensureTab("g3", "/w", "p", LOCAL);
    tab.pending = [pend("c1", "awaiting"), pend("c2", "awaiting")];
    const asking = (call: string | null) =>
      tm.onFace("g3", { ...liveFace("needs_you"), needs: { kind: "approve", tool: "Bash", call, what: "w", text: "t", head: "h", headCode: null, tone: "need", rank: 1, sinceMs: null, ask: null, manualText: null } });
    const states = () => ["c1", "c2"].map((c) => stepOf(tab, c)?.state ?? null);
    asking("c1");
    expect(states(), "在等 c1：c2 排在后面，照事实").toEqual(["awaiting", "awaiting"]);
    asking("c2");
    expect(states(), "在等 c2：c1 已答过").toEqual([null, "awaiting"]);
    asking("c9");
    expect(states(), "在等的那步事实里还没有：前面的都已答过").toEqual([null, null]);
    asking(null);
    expect(states(), "说不出是哪一步：照事实").toEqual(["awaiting", "awaiting"]);
  });

  it("★ 建卡时：事实说在等、脸说不在等 ⇒ 那一步先不画（等事实）；脸说在等 ⇒ 建出来就照事实画", () => {
    const tm = makeTM();
    const tab = tm.ensureTab("g2", "/w", "p", LOCAL);
    tab.pending = [pend("c1", "awaiting")];
    const host = { runLabelOf: () => undefined, markNewRunCard: () => {} };
    tm.onFace("g2", liveFace("working"));
    expect(tabRenderContext(tab, host, false).stepWait?.("c1"), "建卡时不画：等事实").toBeUndefined();
    tm.onFace("g2", liveFace("needs_you"));
    expect(tabRenderContext(tab, host, false).stepWait?.("c1")?.state).toBe("awaiting");
  });
});


describe("agent 来话的事件条：标签按运行表查（流视图把运行表交给渲染）", () => {
  it("★ 运行表里有那个运行 ⇒ 事件条用表里的标签，不用来话自带的名字", () => {
    const tm = makeTM();
    tm.ensureTab("l3", "/w", "p", LOCAL);
    tm.switchTo("l3");
    tm.onSessionRuns({ sid: "l3", runs: [{ run: "a7", label: "审面板交互", label_text: "核心·审面板交互" }], ended: [] } as never);
    const label = (tm as unknown as { view: { host: { runLabelOf(sid: string, run: string): string | undefined } } }).view.host.runLabelOf;
    expect(label("l3", "a7")).toBe("核心·审面板交互");
    expect(label("l3", "zz"), "表里没有 ⇒ 不给，用来话自带的").toBeUndefined();
  });
});


describe("新出现的一行淡入（起步那一批不算）", () => {
  it("第一批画出去之前建的行不带淡入；之后再长出来的带；动画放完就摘", () => {
    const tm = makeTM();
    tm.ensureTab("l1", "/w", "p", LOCAL);
    const row = (sid: string): HTMLElement => home(tm).bar.tabButtons.get(sid)!.root;
    expect(row("l1").classList.contains("tab-enter"), "起步那一行不淡入").toBe(false);
    tm.ensureTab("l2", "/w2", "q", LOCAL);
    expect(row("l2").classList.contains("tab-enter"), "之后新出现的一行淡入").toBe(true);
    row("l2").dispatchEvent(new Event("animationend"));
    expect(row("l2").classList.contains("tab-enter")).toBe(false);
  });
});
