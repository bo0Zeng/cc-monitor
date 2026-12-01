// 标签页的判据（vitest + jsdom，真 TabManager）：会话事实落到 tab 上 · 记录文件那一句 · 标签页的名字照抄核心那一格。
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

import { fmtDur } from "../../../src/frontend/ui/duration-format";
import { owned } from "../../test-support/owned-tab-manager.ts";
import { needsOf, stateLine, waitedOf } from "../../../src/frontend/ui/features/sessions/session-face";
import { invoke } from "@tauri-apps/api/core";
import { chanArgsJson, chanReply, isChanCall, refusedReply, UNSUPPORTED } from "../../test-support/chan-fake";
import type { SessionFacts } from "../../../src/frontend/ui/features/sessions/session-reads";
import { TabManager } from "../../../src/frontend/ui/features/sessions/tabs";
import { announced, goldenFace, liveFace } from "../../test-support/session-faces";
import type { SessionFace } from "../../../src/frontend/ui/generated/SessionFace";
import { buildStepLine } from "../../../src/frontend/ui/features/sessions/record/cards/step-line";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { recordFileWiring } from "../../../src/frontend/ui/features/sessions/record/record-file-notice";
import { copyPattern } from "../../test-support/copy-pattern";
import { UNTIL_CEILING } from "../../test-support/wall-ceiling";
import { usageOf, home, makeTM, cardText } from "./tabs-rig";


// ════════════════════════════════════════════════════════════════════════════
// 会话事实：**后端给了什么 ⇒ tab 上是什么**
// ════════════════════════════════════════════════════════════════════════════
//
// 分叉血缘 · 改动文件集 · 最新 usage 由后端出成品（帧命令 `history-facts`，`session-reads.ts` 第五问）。
// 口径（首条锁定 · 近因序 · 上界 · 取文件序最后一条）全在后端判据（`tests/backend/observe/recognize/facts_tests.rs`）；
// 这一组只钉前端那一侧：成品原样落到 tab 上、每问只交路径、只刷变了的那几块、要不到就出声。
// 子 agent 的列表与状态不在会话事实里（运行表，`tests/frontend/ui/runs.vitest.ts`）。
// 夹具只造结构（sid / 路径 / 占位 id），不采会话正文。
describe("〔STC〕会话事实：后端给了什么 ⇒ tab 上是什么", () => {
  const facts = (p: Partial<SessionFacts> = {}): SessionFacts => ({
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
    ...p,
  });
  const line = (sid: string, seq: number, origin: string | null = null) =>
    ({
      session_id: sid,
      cwd: "/home/u/proj",
      path: `/home/u/proj/${sid}.jsonl`,
      seq,
      origin,
      record: { t: "said", id: `${sid}-${seq}` },
    }) as never;
  /** 等在途的那几趟通道往返落完（每趟是若干个微任务 ＋ 一次宏任务，多等几轮）。 */
  const settle = async (): Promise<void> => {
    for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0));
  };
  /** 后台 tab 的第一趟会话事实排在当前那一趟之后、空闲时才要（`tab-cold-reads.ts`）：等到 `sid` 那一问真发出去、答落下来。 */
  const idleTurn = async (sid: string): Promise<void> => {
    await vi.waitFor(() => expect(asked.some((a) => a.path.endsWith(`/${sid}.jsonl`)), `后台 ${sid} 那一趟没轮到`).toBe(true), UNTIL_CEILING);
    await settle();
  };
  /** 记下每一问的 `(origin, path, body)`；答法由 `answer` 现算（抛 ⇒ 通道那一跳的失败形状原样抛）。 */
  let asked: { origin: string; path: string; body: unknown }[] = [];
  const answerFacts = (answer: (path: string) => unknown): void => {
    asked = [];
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (!isChanCall(cmd, args, "history-facts")) return undefined;
      const body = chanArgsJson(args) as { path: string };
      asked.push({ origin: args.origin, path: body.path, body });
      return chanReply(answer(body.path));
    });
  };
  let tm: TabManager;
  beforeEach(() => {
    vi.clearAllMocks();
    tm = makeTM();
  });
  afterEach(() => {
    vi.mocked(invoke).mockReset();
    vi.mocked(invoke).mockResolvedValue(undefined);
  });

  it("#63① 成品带分叉来的那一句 ⇒ 悬停卡照摆那一句（字是那台照父会话起名写好的，界面不拼编号；标题里的 ↳ 是核心写进整行的，界面不加）", async () => {
    const said = "那台写的分叉自那一句";
    answerFacts(() => facts({ forkedLine: said }));
    tm.onLine(line("fork-sid", 0));
    await settle();
    const tab = home(tm).store.tabs.get("fork-sid")!;
    expect(tab.forkedLine).toBe(said);
    expect(tab.title.includes("↳"), "界面不往标题上加记号").toBe(false);
    expect(cardText(tm, "fork-sid").split("\n")).toContain(said);
    expect(cardText(tm, "fork-sid"), "不再自己拼「分叉自 编号前 8 位」").not.toContain("abcd1234");
  });

  /** 脸：在等、带那一份（`call`），会走的那一截从 `from` 起。 */
  const waitingOn = (call: string, from = Date.now() - 125_000): SessionFace => ({
    ...liveFace("needs_you"),
    needs: { kind: "approve", tool: "Bash", call, what: call, text: "核心·等批准", head: "h", headCode: call, tone: "need", rank: 1, sinceMs: null, ask: null, manualText: "核心·只能在终端里答" },
    clock: { text: "核心·等批准 · {dur}", from },
  });
  const awaiting = (id: string) => ({ id, name: "Bash", what: id, at: null, atMs: null, state: "awaiting" as const, why: null, text: null, whyText: null });

  it("★ 在等的那一份只跟脸走：脸带 ⇒ 就是它（会话事实里没有也照）；脸换一份 ⇒ 当场换；脸离开在等 ⇒ 没有，不等事实", async () => {
    answerFacts(() => facts());
    tm.onLine(line("nw", 0));
    tm.onFace("nw", waitingOn("c1"));
    await settle();
    const tab = home(tm).store.tabs.get("nw")!;
    expect(needsOf(tab)?.call).toBe("c1");
    tm.onFace("nw", waitingOn("c2"));
    expect(needsOf(tab)?.call, "直接换到另一轮在等").toBe("c2");
    tm.onFace("nw", liveFace("working"));
    expect(needsOf(tab), "答完了：脸一到就没有").toBeNull();
    tm.onFace("nw", goldenFace("ended"));
    expect(needsOf(tab)).toBeNull();
  });

  it("★ 已等只算「此刻 − from」：脸上的起点已是本机的（别台的由本机后端收下就换好），界面不读 `sentAt`，带一个差一小时的也照 125 s", async () => {
    answerFacts(() => facts());
    tm.onLine(line("sk", 0));
    const from = Date.now() - 125_000;
    for (const skew of [3_600_000, -3_600_000]) {
      tm.onFace("sk", { ...waitingOn(`c${skew}`, from), sentAt: Date.now() + skew });
      await settle();
      const tab = home(tm).store.tabs.get("sk")!;
      expect(waitedOf(tab, Date.now()), `sentAt 差 ${skew} ms`).toBe(fmtDur(125));
      expect(stateLine(tab, Date.now()).text).toBe(`核心·等批准 · ${fmtDur(125)}`);
    }
    // 同一张脸再来（重报 · 重连），只差发帧时刻 ⇒ 不算变了：tab 上那一份照旧。
    const tab = home(tm).store.tabs.get("sk")!;
    const kept = tab.face;
    tm.onFace("sk", { ...waitingOn("c-3600000", from), sentAt: Date.now() + 5_000 });
    expect(tab.face, "只差 sentAt 不换").toBe(kept);
  });

  it("★ 在等 c1 → 直接在等 c2（中间在跑那一帧合掉了）⇒ 流里 c1 那一步不再说等批准、不带已等（事实还说它在等也不作数，画成状态不明），c2 那一步带上；刻度照旧亮", async () => {
    answerFacts(() => facts({ pending: [awaiting("c1"), awaiting("c2")] }));
    tm.onLine(line("tt", 0));
    tm.switchTo("tt");
    tm.onFace("tt", waitingOn("c1"));
    await settle();
    const tab = home(tm).store.tabs.get("tt")!;
    const rows = ["c1", "c2"].map((c) => {
      const row = buildStepLine("Bash", { tool: "Bash", arg: c, known: true } as never, c);
      tab.streamEl.appendChild(row);
      return row;
    });
    tm.rereadFacts("tt");
    await settle();
    const rail = () => (tab.turnRail as unknown as { host: { waiting(): boolean } }).host.waiting();
    const right = () => rows.map((r) => r.querySelector(".step-right")?.textContent ?? "");
    expect([rail(), ...right()]).toEqual([true, fmtDur(125), ""]);
    expect(rows[0].dataset.state).toBe("awaiting");
    tm.onFace("tt", waitingOn("c2", Date.now() - 5_000));
    expect([rail(), right()[1]], "脸上那一份换了 ⇒ 当场重画").toEqual([true, fmtDur(5)]);
    expect(right()[0], "c1 不再带已等").not.toBe(fmtDur(125));
    expect(rows[0].dataset.state, "c1 已批、事实还没重读：不许还画成等批准，画成状态不明").toBe("unclear");
  });

  it("★ 事实要不到、脸已不在等 ⇒ 刻度与那一步不再说在等（记录不在了 · 那一跳失败 · 放弃了，各一形）；脸又说在等 ⇒ 照手上的事实画回", async () => {
    const forms: [string, SessionFace, unknown][] = [
      ["gone", goldenFace("gone"), refusedReply("io", "核心·记录不在了")],
      ["blip", liveFace("working"), refusedReply("io", "核心·那一跳没答")],
      ["old", liveFace("working"), UNSUPPORTED],
    ];
    const fail = new Map<string, unknown>();
    asked = [];
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (!isChanCall(cmd, args, "history-facts")) return undefined;
      const body = chanArgsJson(args) as { path: string };
      asked.push({ origin: args.origin, path: body.path, body });
      const sid = [...fail.keys()].find((s) => body.path.endsWith(`/${s}.jsonl`));
      if (sid !== undefined) throw fail.get(sid);
      const call = body.path.split("/").pop()!.replace(".jsonl", "");
      return chanReply(facts({ pending: [awaiting(call)] }));
    });
    for (const [sid, face, err] of forms) {
      tm.onLine(line(sid, 0));
      tm.switchTo(sid);
      tm.onFace(sid, waitingOn(sid));
      await settle();
      const tab = home(tm).store.tabs.get(sid)!;
      const row = buildStepLine("Bash", { tool: "Bash", arg: sid, known: true } as never, sid);
      tab.streamEl.appendChild(row);
      tm.rereadFacts(sid);
      await settle();
      const rail = () => (tab.turnRail as unknown as { host: { waiting(): boolean } }).host.waiting();
      const said = () => [rail(), row.querySelector(".step-await")?.textContent ?? null, row.querySelector(".step-right")?.textContent ?? ""];
      expect(said(), `${sid}：在等时`).toEqual([true, copyText("beSession.needs.approve"), fmtDur(125)]);
      // 那一家转走了 / 记录没了；那台的铃响了，事实却要不到（要不到时手上那份照留，见 facts-source）。
      fail.set(sid, err);
      tm.onFace(sid, face);
      tm.rereadFacts(sid);
      await settle();
      expect([rail(), row.querySelector(".step-await"), row.dataset.state], `${sid}：脸已不在等 ⇒ 那一步不再说在等（手上事实说在等、脸说不在 ⇒ 说不清就说说不清）`).toEqual([false, null, "unclear"]);
      expect(row.querySelector(".step-right")?.textContent, `${sid}：不带已等多久`).not.toBe(fmtDur(125));
      // 脸又说在等（事实照旧要不到）⇒ 照手上那份事实当场画回在等，不等下一份事实。
      tm.onFace(sid, waitingOn(sid));
      expect([rail(), row.dataset.state, row.querySelector(".step-await")?.textContent], `${sid}：又在等 ⇒ 照事实画回`).toEqual([true, "awaiting", copyText("beSession.needs.approve")]);
    }
  });

  it("★ 在干什么变了、没有新行、那台也不响铃（在跑 → 后台）⇒ 照样再要一份事实：后台那一句是要事实那一刻照活会话表现配的", async () => {
    const bg = { text: "核心·后台任务运行中", clock: null, what: null, count: 1, tone: "busy" as const };
    let cur = facts({ background: null });
    answerFacts(() => cur);
    tm.onLine(line("bw", 0));
    tm.onFace("bw", liveFace("working"));
    await settle();
    const tab = home(tm).store.tabs.get("bw")!;
    expect(tab.backgroundWork).toBeNull();
    cur = facts({ background: bg });
    tm.onFace("bw", liveFace("background_work"));
    await settle();
    expect(tab.backgroundWork?.text, "转成后台：那一句跟上（这一下没有铃 · 没有新行）").toBe(bg.text);
  });


  it("★ 监控板那一格目录照会话事实的 `cwdShown`（那台写好的 `~/…`），不显原样 `projectDir`；事实没到 ⇒ null", async () => {
    answerFacts(() => facts({ projectDir: "/home/u/proj", cwdShown: "~/proj" }));
    tm.onLine(line("gd", 0));
    tm.onFace("gd", liveFace("working"));
    const dir = () => tm.snapshotSessions().find((x) => x.sessionId === "gd")?.cwdShown;
    expect(dir(), "事实没到").toBeNull();
    await settle();
    expect(dir()).toBe("~/proj");
  });

  it("★ 成品说是哪一家 ⇒ tab 记下它（之前不知道 ⇒ `null`，不落 claude）", async () => {
    (globalThis as { __keepAgentUnknown?: boolean }).__keepAgentUnknown = true;
    try {
      answerFacts(() => facts({ agent: "codex" }));
      tm.onLine(line("cx-sid", 0));
      const tab = home(tm).store.tabs.get("cx-sid")!;
      expect(tab.agent, "事实到之前不知道是哪一家").toBeNull();
      await settle();
      expect(tab.agent).toBe("codex");
    } finally {
      (globalThis as { __keepAgentUnknown?: boolean }).__keepAgentUnknown = false;
    }
  });

  it("成品带「机器 · 目录」那一句 ⇒ 悬停卡照摆那一行，不另摆机器名与目录两行；不带 ⇒ 不说", async () => {
    // 夹具那一句与目录、机器名都故意不同：界面若还在自己摆 machineName · projectDir，就红。
    const said = "那台写的在哪一句";
    let whereLine: string | undefined = said;
    answerFacts(() => facts({ projectDir: "/w/where-proj", ...(whereLine === undefined ? {} : { whereLine }) }));
    tm.onLine(line("wh", 0));
    await settle();
    const tab = home(tm).store.tabs.get("wh")!;
    const tip = () => cardText(tm, "wh").split("\n");
    expect(tab.whereLine).toBe(said);
    expect(tip()).toContain(said);
    expect(tip()).not.toContain("/w/where-proj");
    whereLine = undefined;
    tm.onLine(line("wh", 1));
    await settle();
    expect(tab.whereLine).toBeNull();
    expect(tip()).not.toContain(said);
  });

  it("悬停卡不写「写入进程 ×n」（开发者向、点一下就是同一件事），也不写「切到此处 · n」", async () => {
    const said = "那台写的写入进程句";
    answerFacts(() => facts({ writers: [4242, 4243], writersLine: said }));
    tm.onLine(line("dup", 0));
    await settle();
    expect(home(tm).store.tabs.get("dup"), "量具自检：那条会话起来了").toBeDefined();
    const tip = cardText(tm, "dup");
    expect(tip).not.toContain(said);
  });

  // 刚起的会话宣告时还没有记录（或老后端宣告不带）⇒ 后端读到记录开头之后经会话事实给项目目录，标题跟上；行里的 cwd 不读。
  it("成品带项目目录 ⇒ tab 记下；没带（null）⇒ 不动 tab 上那一份", async () => {
    answerFacts(() => facts({ projectDir: "/a/proj" }));
    tm.onLine({ ...(line("pd", 0) as object), cwd: "/a/proj/sub" } as never);
    await settle();
    const tab = home(tm).store.tabs.get("pd")!;
    expect(tab.projectDir).toBe("/a/proj");
    answerFacts(() => facts());
    tm.onLine({ ...(line("pd", 1) as object), cwd: "/a/proj/sub" } as never);
    await settle();
    expect(tab.projectDir).toBe("/a/proj");
  });

  it("#63① 成品说不是分叉 ⇒ 不加徽标（区分性）", async () => {
    answerFacts(() => facts());
    tm.onLine(line("plain", 0));
    await settle();
    const tab = home(tm).store.tabs.get("plain")!;
    expect(tab.forkedLine).toBeNull();
    expect(tab.title.startsWith("↳")).toBe(false);
  });

  it("#63① 分叉 ＋ 后到的名字 ⇒ 标题就是核心那一行（恰一个 ↳，界面不叠加）", async () => {
    answerFacts(() => facts({ forkedLine: "分叉自「parent-x」" }));
    tm.createSkeletonTab("f3", "/home/u/proj", LOCAL); // 项目目录由会话宣告给
    tm.onLine(line("f3", 0));
    await settle();
    const tab = home(tm).store.tabs.get("f3")!;
    tm.updateName("f3", "我的功能", "proj ↳ 我的功能");
    expect(tab.title).toBe("proj ↳ 我的功能");
    expect((tab.title.match(/↳/g) ?? []).length).toBe(1);
  });

  it("又长了再问：每一问只交路径；成品整份替换（后端说什么就是什么）", async () => {
    let n = 0;
    const first = facts({ touchedFiles: ["/a"] });
    const second = facts({ touchedFiles: ["/b", "/a"] });
    answerFacts(() => (n++ === 0 ? first : second));
    tm.onLine(line("s", 0));
    await settle();
    tm.onLine(line("s", 1));
    await settle();
    expect(asked.map((a) => Object.keys(a.body as object))).toEqual([["path"], ["path"]]);
    const tab = home(tm).store.tabs.get("s")!;
    expect([...tab.touchedFiles]).toEqual(["/b", "/a"]);
  });

  it("批期不问；批结束当前 tab 当场问，后台 tab 空闲时轮到再问（不只 active，一个一个）", async () => {
    answerFacts((path) => facts(path.includes("b1") ? { forkedLine: "分叉自「src」" } : {}));
    tm.onBatchStart();
    tm.onLine(line("b1", 0));
    tm.onLine(line("b1", 1));
    tm.onLine(line("b2", 0));
    await settle();
    expect(asked).toEqual([]);
    tm.onBatchEnd();
    await settle();
    expect(asked.map((a) => a.path), "批结束当场只问当前那一个").toEqual(["/home/u/proj/b1.jsonl"]);
    await idleTurn("b2");
    expect(asked.map((a) => a.path).sort()).toEqual(["/home/u/proj/b1.jsonl", "/home/u/proj/b2.jsonl"]);
    expect(home(tm).store.tabs.get("b1")!.forkedLine).toBe("分叉自「src」");
  });

  it("改动文件集：成品原样透传给监控板 peek（近因序由后端排）；远端问的是那台", async () => {
    answerFacts(() => facts({ touchedFiles: ["/proj/b.rs", "/proj/a.ts"] }));
    tm.onLine(line("s-local", 0));
    tm.onLine(line("s-remote", 0, "devbox"));
    await settle();
    await idleTurn("s-remote");
    expect(tm.peekSession("s-local")!.recentFiles).toEqual(["/proj/b.rs", "/proj/a.ts"]); // 尾 = 最近改
    expect(asked.find((a) => a.path.includes("s-remote"))?.origin).toBe("devbox"); // 远端问的是那台
  });

  it("F88b usage：active 的成品一到就推给 HUD；后台 tab 不推；切过去时推那一格", async () => {
    const seen: [string | null, string | null][] = [];
    tm.active.subscribe((a) => seen.push([a.usage?.model ?? null, a.usage?.promptTokensText ?? null])); // 订阅 store（原先是回调）
    answerFacts((path) =>
      facts({ usage: path.includes("u1") ? usageOf(42, "m-a") : usageOf(7, null) }),
    );
    tm.onLine(line("u1", 0)); // 第一个 tab 自动成为 active
    tm.onLine(line("u2", 0));
    await settle();
    // 切换那一格的推送在 rAF 里（`switchTo`），与事实到达谁先谁后不定 ⇒ 等「最后一次」落定，不钉次序。
    await vi.waitFor(() => expect(seen.at(-1)).toEqual(["m-a", "核心·42"]), UNTIL_CEILING);
    expect(seen.some(([, t]) => t === "核心·7")).toBe(false); // 后台 tab 的事实到了不推
    tm.switchTo("u2");
    await vi.waitFor(() => expect(seen.at(-1)).toEqual([null, "核心·7"]), UNTIL_CEILING);
    expect(home(tm).store.tabs.get("u2")!.usage?.promptTokensText).toBe("核心·7"); // 监控板那一格读的也是它（`snapshotSessions`）
    expect(tm.peekSession("u1")!.model).toBe("m-a");
  });

  // 「当前 tab 变了」改订阅 store 之后的时机差：同值不通知（原先两个回调同值也照调）。
  it("★ 〔GAP1〕当前 tab 那一格同值不通知：可用性重报一次同样的值 ⇒ 零通知；切到别的 tab ⇒ 恰一次", async () => {
    answerFacts((path) => facts({ usage: path.includes("v1") ? usageOf(5, "m") : null }));
    tm.onLine(line("v1", 0));
    tm.onLine(line("v2", 0));
    await settle();
    await vi.waitFor(() => expect(tm.active.get().usage?.promptTokensText).toBe("核心·5"), UNTIL_CEILING);
    const seen: unknown[] = [];
    tm.active.subscribe((a) => seen.push(a));
    (tm as unknown as { onFactsAvailability(sid: string): void }).onFactsAvailability("v1");
    expect(seen, "值没变却通知了").toEqual([]);
    tm.switchTo("v2");
    await vi.waitFor(() => expect(seen.length).toBe(1), UNTIL_CEILING);
    expect(seen).toEqual([{ sid: "v2", title: home(tm).store.tabs.get("v2")!.title, usage: null, unavailable: null, projectDir: null, modelText: null, account: null }]);
  });

  // 状态栏账号按钮读当前 tab 那一格：那台脸上说的号到了 / 变了 ⇒ 当场跟上；别的 tab 的脸不惊动它。
  it("当前 tab 那一格的号照脸上说的：到了 ⇒ 跟上；后台 tab 的脸不通知", async () => {
    tm.onLine(line("w1", 0));
    tm.onLine(line("w2", 0));
    await settle();
    await vi.waitFor(() => expect(tm.active.get().sid).toBe("w1"), UNTIL_CEILING);
    const seen: Array<string | null> = [];
    tm.active.subscribe((a) => seen.push(a.account));
    tm.onFace("w2", { ...liveFace("working"), account: "c" });
    expect(seen, "后台 tab 的脸惊动了当前那一格").toEqual([]);
    tm.onFace("w1", { ...liveFace("working"), account: "b" });
    expect(seen).toEqual(["b"]);
  });

  it("要不到（老后端不认这条命令）⇒ active 的 HUD 出声（原因非空）、此后不再问；可用 ⇒ 说 null", async () => {
    const said: (string | null)[] = [];
    tm.active.subscribe((a) => said.push(a.unavailable)); // 订阅 store（原先是回调）
    vi.mocked(invoke).mockImplementation(async (cmd: string, args?: unknown) => {
      if (isChanCall(cmd, args, "history-facts")) throw UNSUPPORTED;
      return undefined;
    });
    tm.onLine(line("old", 0));
    await settle();
    const calls = () => vi.mocked(invoke).mock.calls.filter((c) => isChanCall(c[0] as string, c[1], "history-facts")).length;
    expect(calls()).toBe(1);
    expect(said.at(-1)).toMatch(copyPattern("peerVersion.said.old"));
    tm.onLine(line("old", 1));
    await settle();
    expect(calls()).toBe(1); // 结构性失败 ⇒ 不再问
    answerFacts(() => facts());
    tm.onLine(line("fine", 0));
    await settle();
    tm.switchTo("fine");
    await vi.waitFor(() => expect(said.at(-1)).toBeNull(), UNTIL_CEILING); // 切换那一格的推送在 rAF 里
  });
});


// ===== 活会话的记录文件不见了 / 被改过 ⇒ 那个 tab 顶上说一句，不碰会话状态 =====
// 要求：「删了 / 改名 ⇒ 出声（该 tab 说一句『记录文件不见了』），不崩、不误判结束」。
// 接线（`record-file-notice.ts::recordFileWiring`）喂的是**真的** `TabManager.streamElOf` 与 `onLine`，与 `main.ts` 同一形。
describe("〔FW1〕记录文件的出声", () => {
  const mk = (seq: number) => ({
    session_id: "rf-sid",
    cwd: "/p",
    path: "/p/rf-sid.jsonl",
    seq,
    record: { t: "reply", id: `rf-${seq}` } as never,
  });
  const noticeText = (tm: TabManager): string | null => {
    const first = tm.streamElOf("rf-sid")?.firstElementChild as HTMLElement | null | undefined;
    return first && first.dataset.recordFileNotice !== undefined ? first.textContent : null;
  };

  it("「不见了」画在那个 tab 顶上、会话状态不动；又来一行 ⇒ 收掉；「已从头重读」那句留着", () => {
    const tm = makeTM();
    const rf = recordFileWiring((sid) => tm.streamElOf(sid));
    const line = (seq: number): void => {
      tm.onLine(mk(seq) as never);
      rf.afterLine("rf-sid");
    };
    line(0);
    const before = home(tm).store.tabs.get("rf-sid")!.face;
    // 那一句是后端写好的（格里带来的），这里照摆、不照取值自己映。
    rf.onSessionFileNotice("rf-sid", "gone", "甲句");
    expect(noticeText(tm)).toBe("甲句");
    expect(home(tm).store.tabs.get("rf-sid")!.face, "记录文件不见了就改了会话状态（误判结束）").toEqual(before);
    line(1);
    expect(noticeText(tm), "又来了一行，「不见了」那句还挂着").toBeNull();
    rf.onSessionFileNotice("rf-sid", "rewritten", "乙句");
    line(2);
    expect(noticeText(tm), "重读那句被下一行收掉了").toBe("乙句");
    rf.onSessionFileNotice("rf-sid", "truncated", "丙句");
    expect(noticeText(tm), "新的一句没盖掉旧的").toBe("丙句");
    // 只有 `gone` 那一句下一行收。没有这个 tab ⇒ 不画、不抛。
    line(3);
    expect(noticeText(tm), "不是「不见了」那句，下一行不该收").toBe("丙句");
    expect(() => rf.onSessionFileNotice("no-such-sid", "gone", "甲句")).not.toThrow();
  });
});


// 叫会话什么是核心的账（`session_label` · `session_line`）：标签页照抄会话帧上的名字 `label` 与写好的整行 `title`，不排版。
// 不在看的会话改了名，那一格照样来、标签页照样跟着变；标题记录不再喂标签页。
describe("标签页的名字照抄核心那一格", () => {
  it("名字先于 tab 到 ⇒ 建 tab 时用上；之后改名 ⇒ 跟着变；整行原样（远端也不加机器名）", async () => {
    document.body.innerHTML = "";
    const barEl = document.createElement("div");
    const streamRootEl = document.createElement("div");
    document.body.append(barEl, streamRootEl);
    const tm = owned(announced(new TabManager(barEl, streamRootEl, () => {})));
    tm.updateName("n1", "修一下登录", "proj 修一下登录");
    tm.ensureTab("n1", "/w/proj", "/p/n1.jsonl", LOCAL);
    const tab = home(tm).store.tabs.get("n1")!;
    expect(tab.title).toBe("proj 修一下登录");
    expect(tab.label).toBe("修一下登录");
    tm.updateName("n1", "改", "proj ↳ 改");
    expect(tab.title).toBe("proj ↳ 改");
    tm.ensureTab("n2", "/w/q", "/p/n2.jsonl", "box");
    tm.updateName("n2", "登录修复", "q 登录修复");
    expect(home(tm).store.tabs.get("n2")!.title).toBe("q 登录修复");
  });

  // 会话头 · 窗口标题跟「当前 tab」那一格刷：当前那条改了名也得通知（原先那一格不带名字 ⇒ 同值不通知，会话头停在
  // 「没有说过话的会话」，标签页那一行却已经是第一句）。别的 tab 改名不惊动它。
  it("当前 tab 改了名 ⇒ 「当前 tab」那一格通知一次、带上新标题；别的 tab 改名不通知", async () => {
    document.body.innerHTML = "";
    const barEl = document.createElement("div");
    const streamRootEl = document.createElement("div");
    document.body.append(barEl, streamRootEl);
    const tm = owned(announced(new TabManager(barEl, streamRootEl, () => {})));
    tm.ensureTab("a1", "/w/proj", "/p/a1.jsonl", LOCAL);
    tm.ensureTab("a2", "/w/proj", "/p/a2.jsonl", LOCAL);
    tm.switchTo("a1");
    await vi.waitFor(() => expect(tm.active.get().sid).toBe("a1"), UNTIL_CEILING);
    const seen: Array<string | null> = [];
    tm.active.subscribe((a) => seen.push(a.title));
    tm.updateName("a2", "别的那条", "proj 别的那条");
    expect(seen, "别的 tab 改名惊动了当前那一格").toEqual([]);
    tm.updateName("a1", "RT1 第一句", "proj RT1 第一句");
    expect(seen).toEqual([home(tm).store.tabs.get("a1")!.title]);
    expect(seen[0]).toContain("RT1 第一句");
  });
});
