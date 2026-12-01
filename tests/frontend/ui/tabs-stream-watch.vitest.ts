// 标签页的判据（vitest + jsdom，真 TabManager）：在看哪个会话 · 补上没上流的那段 · 冷起只先问当前 tab。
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

import { invoke } from "@tauri-apps/api/core";
import { chanArgsJson, chanReply, isChanCall, UNSUPPORTED, withSessionReads, recordReadCalls, recordReadOf } from "../../test-support/chan-fake";
import type { SessionFacts } from "../../../src/frontend/ui/features/sessions/session-reads";
import { TabManager } from "../../../src/frontend/ui/features/sessions/tabs";
import * as startupPerf from "../../../src/frontend/ui/features/sessions/startup-perf";
import { liveFace } from "../../test-support/session-faces";
import type { SessionFace } from "../../../src/frontend/ui/generated/SessionFace";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { REPO_ROOT } from "../../test-support/repo-root.ts";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { UNTIL_CEILING } from "../../test-support/wall-ceiling";
import { home, makeTM } from "./tabs-rig";


// 〔流只发要看的会话〕主窗口报「在看哪个会话」；会话刚进那台那条流的名单（`watch` 格）⇒ 没在看那段没上流的补上。
describe("〔stream-watch〕在看哪个会话 · 补上没上流的那段", () => {
  let tm: TabManager;
  beforeEach(() => {
    vi.clearAllMocks();
    tm = makeTM();
    // 当前 tab 是别的那一个：被补的 tab 在后台（切进来那一脚往上翻的取回不掺进来）。
    tm.ensureTab("front", null, "/p/front.jsonl", LOCAL);
    tm.switchTo("front");
  });
  const line = (sid: string, seq: number) =>
    ({ session_id: sid, cwd: "/p", path: `/p/${sid}.jsonl`, seq, record: { t: "reply", id: `${sid}-${seq}` } as never }) as never;
  /** 按行号取：`[from, until ?? END)` 一页答完。 */
  const END = 3000;
  /** `hold`：给了 ⇒ 那个会话的按行号取等它放行再答。 */
  const answerLines = (hold?: (sid: string) => Promise<void> | undefined) =>
    vi.mocked(invoke).mockImplementation(withSessionReads((cmd: string, args?: Record<string, unknown>) => {
      if (cmd !== "read_session_lines") return Promise.resolve(undefined);
      const sid = String(args!.jsonlPath).replace(/^\/p\/|\.jsonl$/g, "");
      const from = args!.from as number;
      const until = (args!.until as number | undefined) ?? END;
      return (hold?.(sid) ?? Promise.resolve()).then(() => ({
        from,
        next: until,
        eof: args!.until === undefined,
        payloads: Array.from({ length: until - from }, (_, k) => line(sid, from + k)),
      }));
    }) as never);
  const lineReads = () =>
    recordReadCalls(vi.mocked(invoke).mock.calls, "read_session_lines").filter((a) => (a as { jsonlPath: string }).jsonlPath !== "/p/front.jsonl").map((a) => {
      const { from, until } = a as { from: number; until?: number };
      return { from, until };
    });
  const settle = () => new Promise((r) => setTimeout(r, 0));

  it("切 tab ⇒ 报壳「主窗口在看这一个」（哪台 · 哪个会话）", () => {
    tm.ensureTab("wa", null, "/p/wa.jsonl", LOCAL);
    tm.ensureTab("wb", null, "/p/wb.jsonl", "box");
    tm.switchTo("wb");
    const reports = vi.mocked(invoke).mock.calls.filter((c) => c[0] === "watch_sessions").map((c) => c[1]);
    expect(reports.at(-1)).toEqual({ sessions: [{ origin: "box", sessionId: "wb" }] });
  });

  it("缺口不大 ⇒ 从见过的、上流点之下最大那一行之后按行号取到上流点，取回的落进 tab", async () => {
    answerLines();
    for (let s = 0; s < 10; s++) tm.onLine(line("wg", s));
    tm.onLine(line("wg", 50)); // 上流点那一行比应答先到
    tm.onSessionWatch(LOCAL, { sid: "wg", path: "/p/wg.jsonl", seq: 50 });
    await settle();
    expect(lineReads()).toEqual([{ from: 10, until: 50 }]);
    const t = home(tm).store.tabs.get("wg")!;
    for (let s = 0; s <= 50; s++) expect(t.seenSeqs.has(s), `第 ${s} 行没补上`).toBe(true);
  });

  it("★ 补上的那段落进 tab 之后，过程的划段重新要一次（不然新补的卡按补之前那一份归进还开着的那一段过程、折着看不见）", async () => {
    answerLines();
    const lines = vi.mocked(invoke).getMockImplementation()!;
    vi.mocked(invoke).mockImplementation((async (cmd: string, args?: unknown) =>
      isChanCall(cmd, args, "history-turns") ? chanReply({ from: 0, end: 0, turns: [] }) : lines(cmd, args as never)) as never);
    const turnsAsks = () =>
      vi.mocked(invoke).mock.calls.filter((c) => {
        const a = c[1] as { op?: string; payload?: number[] };
        return c[0] === "chan_call" && a.op === "history-turns" && (JSON.parse(new TextDecoder().decode(new Uint8Array(a.payload ?? []))) as { path?: string }).path === "/p/wf.jsonl";
      }).length;
    for (let s = 0; s < 10; s++) tm.onLine(line("wf", s));
    tm.switchTo("wf"); // 后台 tab 的第一趟排着（`tab-cold-reads.ts`）；切过来才当场要
    for (let k = 0; k < 5; k++) await settle();
    const before = turnsAsks();
    tm.onLine(line("wf", 50));
    for (let k = 0; k < 5; k++) await settle();
    const live = turnsAsks();
    expect(live, "实时来一行就要一次").toBe(before + 1);
    tm.onSessionWatch(LOCAL, { sid: "wf", path: "/p/wf.jsonl", seq: 50 });
    for (let k = 0; k < 5; k++) await settle();
    expect(lineReads()).toEqual([{ from: 10, until: 50 }]);
    expect(turnsAsks(), "补上的那段落了以后没再要划段").toBeGreaterThan(live);
  });

  it("缺得多 ⇒ tab 整份重来，只取上流点之下那一截尾巴：先取视口那一截到末尾（重来时丢掉的实时行也在里面），再取更早的那一截", async () => {
    answerLines();
    for (let s = 0; s < 10; s++) tm.onLine(line("wbig", s));
    tm.onLine(line("wbig", 2000));
    const before = home(tm).store.tabs.get("wbig")!;
    tm.onSessionWatch(LOCAL, { sid: "wbig", path: "/p/wbig.jsonl", seq: 2000 });
    for (let k = 0; k < 5; k++) await settle();
    const reads = lineReads();
    expect(reads, "先取视口那一截、再取更早那一截，两截接得上、合起来正好是上流点之下 600 行").toEqual([
      { from: reads[0]!.from, until: undefined },
      { from: 1400, until: reads[0]!.from },
    ]);
    expect(reads[0]!.from, "视口那一截不在上流点之下 600 行里").toBeGreaterThan(1400);
    const t = home(tm).store.tabs.get("wbig")!;
    expect(t, "缺得多却没整份重来").not.toBe(before);
    expect(t.seenSeqs.has(5), "重来之后旧的那段还在账上").toBe(false);
    expect(t.seenSeqs.has(1400) && t.seenSeqs.has(2000) && t.seenSeqs.has(END - 1)).toBe(true);
  });

  it("★ 缺得多整份重来时先取回再换：视口那一截取回之前旧的那一份照摆着（不留空帧），取回来同一个任务里换上", async () => {
    let release!: () => void;
    const gate = new Promise<void>((r) => (release = r));
    let held = false;
    answerLines((sid) => (sid === "wgap" && held ? gate : undefined));
    for (let s = 0; s < 10; s++) tm.onLine(line("wgap", s));
    tm.switchTo("wgap");
    for (let k = 0; k < 3; k++) await settle();
    const before = home(tm).store.tabs.get("wgap")!;
    held = true;
    tm.onSessionWatch(LOCAL, { sid: "wgap", path: "/p/wgap.jsonl", seq: 2000 });
    for (let k = 0; k < 3; k++) await settle();
    expect(home(tm).store.tabs.get("wgap"), "取回之前就把旧的拆了（空帧）").toBe(before);
    expect(before.streamEl.isConnected, "取回之前旧的流已经摘下").toBe(true);
    release();
    for (let k = 0; k < 6; k++) await settle();
    const t = home(tm).store.tabs.get("wgap")!;
    expect(t, "取回来了却没换").not.toBe(before);
    expect(t.streamEl.isConnected && !before.streamEl.isConnected).toBe(true);
    expect(t.seenSeqs.has(2000) && t.seenSeqs.has(END - 1)).toBe(true);
  });

  it("★ 缺得多整份重来时，已经拿过的轮次与大纲接着续：轮次从还没收尾那一轮的开头、大纲从上次的末端，不从 0 再要", async () => {
    answerLines();
    const lines = vi.mocked(invoke).getMockImplementation()!;
    const turn = { at: 100, uuid: "wr-u", shown: [], folds: [], landed: [], done: false } as never;
    vi.mocked(invoke).mockImplementation((async (cmd: string, args?: unknown) => {
      if (isChanCall(cmd, args, "history-turns")) {
        const from = (chanArgsJson(args as never) as { from: number }).from;
        return chanReply({ from, end: 900, next: null, turns: from <= 100 ? [turn] : [] });
      }
      if (isChanCall(cmd, args, "history-user-inputs")) {
        const from = (chanArgsJson(args as never) as { from: number }).from;
        return chanReply({ from, end: 500, next: null, entries: [] });
      }
      return lines(cmd, args as never);
    }) as never);
    const asks = (op: string) =>
      vi.mocked(invoke).mock.calls
        .filter((c) => isChanCall(c[0] as string, c[1], op))
        .map((c) => chanArgsJson(c[1] as never) as { path: string; from: number })
        .filter((a) => a.path === "/p/wr.jsonl")
        .map((a) => a.from);
    for (let s = 0; s < 10; s++) tm.onLine(line("wr", s));
    tm.switchTo("wr");
    // 停够了（`STAY_MS`）才要第一趟：等那一问真发出去。
    await vi.waitFor(() => expect(asks("history-turns"), "切进来第一趟轮次从 0").toContain(0), UNTIL_CEILING);
    for (let k = 0; k < 5; k++) await settle();
    const t0 = home(tm).store.tabs.get("wr")!;
    await t0.outline.refresh();
    tm.switchTo("front");
    const turnsBefore = asks("history-turns").length;
    const inputsBefore = asks("history-user-inputs").length;
    tm.onSessionWatch(LOCAL, { sid: "wr", path: "/p/wr.jsonl", seq: 2000 });
    for (let k = 0; k < 5; k++) await settle();
    const t = home(tm).store.tabs.get("wr")!;
    expect(t, "缺得多却没重来正文").not.toBe(t0);
    tm.switchTo("wr");
    await vi.waitFor(() => expect(asks("history-turns").length, "重来之后没再要轮次").toBeGreaterThan(turnsBefore), UNTIL_CEILING);
    await t.outline.refresh();
    for (let k = 0; k < 5; k++) await settle();
    const turnsAfter = asks("history-turns").slice(turnsBefore);
    const inputsAfter = asks("history-user-inputs").slice(inputsBefore);
    expect(turnsAfter.length, "重来之后没再要轮次").toBeGreaterThan(0);
    expect(turnsAfter, "重来之后轮次又从 0 整份要").not.toContain(0);
    expect(inputsAfter, "重来之后大纲又从 0 整份要").not.toContain(0);
    expect(t.turnFold.all.map((x) => x.at), "轮次没接过来").toEqual([100]);
  });

  it("冷起那一形（tab 一行都没见过、刚进「在看」名单）⇒ 取回的行喂进去时打首批那一句，取完之后启动 timeline 落一次盘", async () => {
    answerLines();
    tm.ensureTab("wcold", null, "/p/wcold.jsonl", LOCAL);
    tm.switchTo("wcold");
    tm.onSessionWatch(LOCAL, { sid: "wcold", path: "/p/wcold.jsonl", seq: 2000 });
    for (let k = 0; k < 5; k++) await settle();
    const first = lineReads()[0]!;
    expect(first.until, "冷起那一趟：视口那一截取到末尾").toBeUndefined();
    expect(first.from, "冷起那一趟先取的那一截不在上流点之下 600 行里").toBeGreaterThan(1400);
    const arrived = vi.mocked(startupPerf.noteHistoryArrived).mock.invocationCallOrder;
    const fed = vi.mocked(startupPerf.noteHistoryFed).mock;
    const filled = vi.mocked(startupPerf.noteColdFilled).mock.invocationCallOrder;
    expect(arrived.length, "取回的行喂进去时没记首批").toBeGreaterThan(0);
    expect(fed.calls[0]?.[0], "冷起那一趟先喂进去的是视口那一截").toBe(END - first.from);
    expect(filled, "视口那一截落地之后 timeline 该落一次盘").toHaveLength(1);
    expect(filled[0], "落盘要在那一截喂完之后").toBeGreaterThan(fed.invocationCallOrder[0]!);
  });

  it("★ 冷起那一形：先取上流点之下视口那一截、物化出来，更早的那一截还没回也不等（点开新 tab 不空白着等 600 行）", async () => {
    answerLines();
    const lines = vi.mocked(invoke).getMockImplementation()!;
    // 从最老那一行（上流点之下第 600 行）起的取回一直不回：真记录一行几十 KB，那一截要好几页、后端每页从文件头数行
    vi.mocked(invoke).mockImplementation(((cmd: string, args?: unknown) => {
      const read = recordReadOf(cmd, args);
      return read?.[0] === "read_session_lines" && read[1].from === 1400 ? new Promise(() => {}) : lines(cmd, args as never);
    }) as never);
    tm.ensureTab("wfirst", null, "/p/wfirst.jsonl", LOCAL);
    tm.switchTo("wfirst");
    tm.onSessionWatch(LOCAL, { sid: "wfirst", path: "/p/wfirst.jsonl", seq: 2000 });
    for (let k = 0; k < 5; k++) await settle();
    const t = home(tm).store.tabs.get("wfirst")!;
    expect(t.window.floorSeq, "更早那一截没回，视口那一截也没物化（还在等整份尾段）").not.toBeNull();
    expect(t.seenSeqs.has(END - 1), "视口那一截没取到末尾").toBe(true);
    expect(lineReads().some((r) => r.from === 1400), "更早那一截没去取").toBe(true);
  });

  it("连着的不取；别的那份记录（路径对不上）· 别的机器上的同名会话不归这个 tab", async () => {
    answerLines();
    for (let s = 0; s < 10; s++) tm.onLine(line("wc", s));
    tm.onSessionWatch(LOCAL, { sid: "wc", path: "/p/wc.jsonl", seq: 10 });
    tm.onSessionWatch(LOCAL, { sid: "wc", path: "/q/other.jsonl", seq: 40 });
    tm.onSessionWatch("box", { sid: "wc", path: "/p/wc.jsonl", seq: 40 });
    await settle();
    expect(lineReads()).toEqual([]);
  });

  it("Codex 样本 ⇒ 它那个 tab 的活动跟着一轮走：一轮开始在跑、一轮完了空闲（帧上那几格照抄）", () => {
    type F = { kind: string; sid?: string; path?: string; face?: SessionFace };
    const frames = readFileSync(resolve(REPO_ROOT, "tests/__fixtures__/codex-session-stream.golden.jsonl"), "utf8")
      .trim()
      .split("\n")
      .map((l) => JSON.parse(l) as F);
    const announced = frames.find((f) => f.kind === "session_added")!;
    const codexSid = announced.sid!;
    tm.ensureTab(codexSid, null, announced.path!, LOCAL);
    const seen: (string | null)[] = [];
    for (const f of frames.filter((x) => x.kind === "session_added" || x.kind === "session_status")) {
      tm.onFace(codexSid, f.face!);
      const live = home(tm).store.tabs.get(codexSid)!.face!.life;
      const doing = live.is === "live" ? (live.activity ?? null) : null;
      if (seen[seen.length - 1] !== doing) seen.push(doing);
    }
    // 宣告不等记录（这一家没有进程状态文件 ⇒ 宣告那一帧判不出，照实写「读记录中」、不先说「运行中」）；读完记录紧跟一帧说闲着。
    expect(seen).toEqual([null, "idle", "working", "idle", "working", "idle"]);
    expect(announced.face!.name).toBe(copyText("beSession.activity.reading"));
    const last = home(tm).store.tabs.get(codexSid)!.face!;
    expect([last.name, last.tone]).toEqual([copyText("beSession.activity.idle"), "plain"]);
  });
});


// 8a ④：N 个 tab 冷起，到当前 tab 画出尾段、它那一趟落地之前，后端只收到当前那一个会话的冷读命令；
// 后台的冷读排在它之后、空闲时一个一个来；切进来停住的插到最前。数命令，不按墙钟。
// 冷读 ＝ 后端要从头扫的那几问：一个 tab 的头一问 `history-facts` · `history-turns` from 0 · 骨架索引 · 大纲清单。夹具只造结构（sid / 路径）。
describe("〔8a ④〕冷起只先问当前 tab：后台的冷读排在当前 tab 那一趟之后、一个一个来", () => {
  const COLD_OPS = new Set(["history-facts", "history-turns", "history-index", "history-user-inputs"]);
  const facts = (): SessionFacts => ({
    agent: "claude",
    startedBy: null,
    children: [],
    startedByText: null,
    childrenText: null,
    touchedFiles: [],
    usage: null,
    projectDir: null,
    writers: [],
    pending: [],
    lastSay: null,
    retries: [],
    notices: [],
    permissionMode: null,
    permissionModeText: null,
    modelText: null,
    modelPick: null,
    tokens: null,
    background: null,
    mcp: [],
    autoAnswer: null,
    autoAnswerChoices: [],
    askEnd: null,
  });
  const line = (sid: string, seq: number) =>
    ({ session_id: sid, cwd: "/p", path: `/p/${sid}.jsonl`, seq, record: { t: "reply", id: `${sid}-${seq}` } }) as never;
  const settle = async (): Promise<void> => {
    for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
  };
  /** 发出去的冷读：哪一问 · 哪个会话（按路径认）。 */
  let cold: { op: string; sid: string }[] = [];
  /** 问过会话事实的会话（头一问才是冷读）。 */
  let factsAsked = new Set<string>();
  /** 扣着不答的会话（它的 facts / turns 挂起，`release` 才答）。 */
  let holding = new Set<string>();
  let held: { sid: string; go: () => void }[] = [];
  let idle: IdleRequestCallback[] = [];
  /** 排过的空闲回调一共几个 · 撤掉了哪几个（编号 ＝ 排的次序）。 */
  let idleAsked = 0;
  let idleCancelled: number[] = [];
  let hadIdle: typeof window.requestIdleCallback;
  let hadCancel: typeof window.cancelIdleCallback;
  const sidOf = (path: string): string => path.replace(/^.*\//, "").replace(/\.jsonl$/, "");
  const release = (sid: string): void => {
    for (const h of held.filter((x) => x.sid === sid)) h.go();
    held = held.filter((x) => x.sid !== sid);
  };
  /** 在途的冷读各属哪个会话（发了、还没答）。 */
  const inflight = (): Set<string> => new Set(held.map((h) => h.sid));
  let tm: TabManager;
  beforeEach(() => {
    vi.clearAllMocks();
    cold = [];
    factsAsked = new Set();
    holding = new Set();
    held = [];
    idle = [];
    idleAsked = 0;
    idleCancelled = [];
    hadIdle = window.requestIdleCallback;
    hadCancel = window.cancelIdleCallback;
    window.requestIdleCallback = ((cb: IdleRequestCallback) => {
      idle.push(cb);
      return ++idleAsked;
    }) as typeof window.requestIdleCallback;
    window.cancelIdleCallback = ((id: number) => void idleCancelled.push(id)) as typeof window.cancelIdleCallback;
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (cmd !== "chan_call") return undefined;
      const a = args as { op: string };
      if (!COLD_OPS.has(a.op)) return undefined;
      const body = chanArgsJson(args as never) as { path: string; from?: number };
      const sid = sidOf(body.path);
      if (!["A", "B", "C"].includes(sid)) return undefined; // 前面几组留下的 TabManager 还在排它们的空闲回调：不算这一组的
      const isCold = a.op === "history-facts" ? !factsAsked.has(sid) : a.op === "history-turns" ? body.from === 0 : true;
      if (a.op === "history-facts") factsAsked.add(sid);
      if (isCold) cold.push({ op: a.op, sid });
      if (a.op !== "history-facts" && a.op !== "history-turns") throw UNSUPPORTED;
      const reply = chanReply(a.op === "history-facts" ? facts() : { from: 0, end: 0, turns: [] });
      if (!holding.has(sid) && !holding.has("*")) return reply;
      return new Promise((resolve) => held.push({ sid, go: () => resolve(reply) }));
    });
    tm = makeTM();
  });
  afterEach(() => {
    window.requestIdleCallback = hadIdle;
    window.cancelIdleCallback = hadCancel;
    vi.mocked(invoke).mockReset();
    vi.mocked(invoke).mockResolvedValue(undefined);
  });
  /** 冷起：一批里三个会话（A 是第一个 ⇒ 当前），每个一格红绿灯，那台推一次「需手动变了」⇒ 各 tab 再问会话事实。 */
  const coldStart = (): void => {
    tm.onBatchStart();
    for (const sid of ["A", "B", "C"]) for (let s = 0; s < 3; s++) tm.onLine(line(sid, s));
    for (const sid of ["A", "B", "C"]) tm.onFace(sid, liveFace("idle"));
    tm.rereadFactsOn(LOCAL);
    tm.onBatchEnd();
  };

  it("当前 tab 那一趟落地之前，冷读只有当前那一个会话的（正控：它的 facts 与 turns 都已发）", async () => {
    holding = new Set(["*"]);
    coldStart();
    await settle();
    expect(home(tm).store.activeId).toBe("A");
    expect(home(tm).store.tabs.get("A")!.window.floorSeq, "当前 tab 尾段已物化").not.toBeNull();
    expect(cold.map((c) => c.op).sort(), "正控：当前 tab 的冷读发了").toEqual(expect.arrayContaining(["history-facts", "history-turns"]));
    // 空闲回调也跑一遍：前台那一趟没落地，空闲时也不发后台的。
    for (let i = 0; i < 10 && idle.length > 0; i++) idle.shift()!({ didTimeout: false, timeRemaining: () => 50 });
    await settle();
    expect([...new Set(cold.map((c) => c.sid))], "后端只收到当前那个会话的冷读").toEqual(["A"]);
  });

  it("当前那一趟落地 ⇒ 后台空闲时一个一个来：任一时刻在途的后台冷读只属一个会话", async () => {
    holding = new Set(["B", "C"]); // 当前那一趟照答（落地），后台的扣着、一个一个放
    coldStart();
    await settle();
    const seen: string[] = [];
    for (let round = 0; round < 10; round++) {
      for (let i = 0; i < 10 && idle.length > 0; i++) idle.shift()!({ didTimeout: false, timeRemaining: () => 50 });
      await settle();
      const now = [...inflight()];
      expect(now.length, `第 ${round} 轮在途的会话：${now.join(",")}`).toBeLessThanOrEqual(1);
      if (now.length === 0) break;
      seen.push(now[0]);
      release(now[0]);
      await settle();
    }
    expect(seen, "B · C 都轮到了，一个一个").toEqual(["B", "C"]);
    expect(cold.filter((c) => c.op === "history-facts").map((c) => c.sid), "每个会话只冷读一次 facts").toEqual(["A", "B", "C"]);
  });

  it("当前那一趟还扣着时切到 C、停住 ⇒ C 的冷读先于排在前面的 B 发出", async () => {
    holding = new Set(["A", "B", "C"]);
    coldStart();
    await settle();
    tm.switchTo("C");
    // 停住了（`STAY_MS`）C 的第一趟会话事实才插到最前：等它真发出去。B 只能经空闲回调轮到，这里的空闲回调不自己跑 ⇒ 之后再判「B 还在排着」是确定的。
    await vi.waitFor(() => expect(cold.some((c) => c.sid === "C" && c.op === "history-facts"), "停住了 C 的会话事实没插到前面").toBe(true), UNTIL_CEILING);
    await settle();
    const sids = [...new Set(cold.map((c) => c.sid))];
    expect(sids.slice(0, 2), "C 插到 B 前面").toEqual(["A", "C"]);
    expect(sids, "B 还在排着").not.toContain("B");
  });
  // 主人拆掉之后才回来的读（测试拆了环境、窗口关了）：不许再排下一趟、不许碰 window；挂着的空闲回调当场撤掉。
  it("主人拆掉以后，在途的冷读再回来 ⇒ 不再排、不碰 window；挂着的空闲回调撤掉", async () => {
    holding = new Set(["B", "C"]); // 当前那一趟照答；后台的扣着
    coldStart();
    await settle();
    for (let i = 0; i < 10 && idle.length > 0 && cold.every((c) => c.sid !== "B"); i++) idle.shift()!({ didTimeout: false, timeRemaining: () => 50 });
    await settle();
    expect([...inflight()], "前提：B 那一趟在途").toEqual(["B"]);
    const pendingIds = Array.from({ length: idle.length }, (_, k) => idleAsked - idle.length + 1 + k);
    tm.dispose();
    expect(idleCancelled.sort(), "挂着的空闲回调（冷读排班那几个）当场撤掉").toEqual(pendingIds.sort());
    const askedAtDispose = idleAsked;
    const coldAtDispose = cold.length;
    // 拆掉以后 window 上的空闲回调一碰就记一笔（测试环境拆掉之后 window 已经不在：碰了就是 ReferenceError）。
    let touched = 0;
    window.requestIdleCallback = (() => ++touched) as typeof window.requestIdleCallback;
    release("B");
    await settle();
    expect(touched, "回来以后又去排下一趟（碰了 window）").toBe(0);
    expect(idleAsked).toBe(askedAtDispose);
    expect(cold.length, "拆掉以后不再发新的冷读").toBe(coldAtDispose);
  });
});
