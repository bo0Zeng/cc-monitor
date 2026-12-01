/**
 * 要求：点 agent 面板的一行开它自己的窗口看它的完整内容 —— 要求「点进一个列表就开一个窗口或者什么」。
 * 窗口里：标题 · 五态与一句说明（状态只读后端运行表）· 它派出的 agent（孙 agent 各开各的窗口）· 完整消息流（派活那段话不画成用户气泡）·
 * 在跑时跟着长 · 往上翻不拽人 · 结束后的结束线 · 系统标题随状态改。
 *
 * 真 `AgentWindow` ＋ 真卡；替身只在边上：会话那一行（`fetchList`）· 按运行读（`loadRunPage`）· 会话流（`followSession` 交来的运行表）· 窗口与事件。
 */
import { liveFace } from "../../test-support/session-faces";
import { describe, it, expect, vi, beforeEach, onTestFinished } from "vitest";
import type { FollowEvent } from "../../../src/frontend/ui/events";
import type { RunInfo } from "../../../src/frontend/ui/generated/RunInfo";
import type { Doc } from "../../../src/frontend/ui/generated/sessions/Doc";

const h = vi.hoisted(() => ({
  sink: null as ((e: unknown) => void) | null,
  pages: [] as Array<{ rows: unknown[]; more?: boolean; fail?: boolean }>,
  /** 那个子运行那份记录的骨架索引（一行一格：`o = seq × 100`）；`null` ⇒ 索引要不到（走按页续读）。 */
  index: null as null | Array<Record<string, unknown>>,
  /** 按偏移取回的正文：行号 ⇒ 那一条记录。 */
  records: new Map<number, unknown>(),
  /** 订上那一下就推来的头一帧（后端订阅时先交此刻那一份）；`null` ⇒ 订上不推，等用例自己推。 */
  firstFrame: null as unknown,
  /** 按偏移取正文这一回失败（取回时一次用掉）。 */
  rangeFail: false,
  titles: [] as string[],
  opened: [] as Array<Record<string, unknown>>,
  emitted: [] as Array<[string, unknown]>,
}));

vi.mock("@tauri-apps/api/window", () => ({
  getCurrentWindow: () => ({
    setTitle: (t: string) => {
      h.titles.push(t);
      return Promise.resolve();
    },
    onCloseRequested: () => Promise.resolve(() => {}),
    unminimize: () => Promise.resolve(),
    setFocus: () => Promise.resolve(),
  }),
}));
vi.mock("@tauri-apps/api/event", () => ({
  emit: (name: string, p: unknown) => {
    h.emitted.push([name, p]);
    return Promise.resolve();
  },
  listen: () => Promise.resolve(() => {}),
}));
vi.mock("../../../src/frontend/ui/ipc/commands", () => ({
  commands: {
    open_session_in_new_window: (a: Record<string, unknown>) => {
      h.opened.push(a);
      return Promise.resolve();
    },
  },
}));
vi.mock("../../../src/frontend/ui/features/sessions/history/history-list-reads", () => ({
  fetchList: () =>
    Promise.resolve({
      rows: [{ sessionId: "s1", face: liveFace("working"), jsonlPath: "/p/s1.jsonl", label: "主会话", untitled: false, agent: "claude", projectName: "proj" }],
    }),
}));
vi.mock("../../../src/frontend/ui/features/sessions/record/record-reads", () => ({
  loadRunPage: (_o: unknown, _p: unknown, _w: unknown, from: number) => {
    const page = h.pages.shift() ?? { rows: [] };
    if (page.fail) return Promise.reject(new Error("夹具·这一页没读到"));
    return Promise.resolve({ run: "a1", path: "/p/s1/a1.jsonl", rows: page.rows, end: from + page.rows.length, more: page.more ?? false });
  },
  readBranch: () => Promise.resolve({ off: [], runs: [], end: 0 }),
  readRange: (_o: unknown, path: string, offset: number, until: number) => {
    if (h.rangeFail) {
      h.rangeFail = false;
      return Promise.reject(new Error("夹具·这一段没取到"));
    }
    const out: unknown[] = [];
    for (let seq = Math.ceil(offset / 100); seq * 100 < until; seq++) {
      const record = h.records.get(seq);
      if (record) out.push({ session_id: "s1", cwd: null, path, seq, origin: "<local>", record });
    }
    // 隔一拍才回（真的通道也是）：卡比 `pull` 那一趟晚落地，不把落地的先后掩盖掉。
    return new Promise((r) => setTimeout(() => r(out), 0));
  },
}));
vi.mock("../../../src/frontend/ui/features/sessions/session-reads", async (orig) => {
  const { indexPages } = await import("../../test-support/pack-index");
  return {
    ...(await orig<typeof import("../../../src/frontend/ui/features/sessions/session-reads")>()),
    readSessionIndex: (_o: unknown, _p: string, from: number) => {
      if (h.index === null) return Promise.resolve({ available: false, reason: "夹具·没有索引", from, end: from, pages: [] });
      const rows = h.index.filter((r) => (r.o as number) >= from);
      const end = rows.length > 0 ? (rows[rows.length - 1]!.o as number) + 100 : from;
      return Promise.resolve({ available: true, from, end, pages: rows.length > 0 ? indexPages(rows) : [] });
    },
  };
});
vi.mock("../../../src/frontend/ui/events", () => ({
  followSession: (_o: unknown, _sid: string, sink: (e: unknown) => void) => {
    h.sink = sink;
    if (h.firstFrame !== null) sink(h.firstFrame);
    return Promise.resolve({ stop: () => {} });
  },
}));

import { AgentWindow } from "../../../src/frontend/ui/features/sessions/views/agent-window";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { noteMachine } from "../../../src/frontend/ui/ipc/chan-caller";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";

const T0 = Date.parse("2026-10-01T10:00:00Z");

function brief(text: string): unknown {
  return { record: { agent: "claude", t: "said", id: "u0", at: "2026-10-01T10:00:00Z", blocks: [{ type: "text", text }], who: { speaker: { kind: "agentTask" }, text } } };
}
/** 助手说的一段：后端交的是块树（`prose`）；只给一句字 ⇒ 一段落。「展开」那一格留空（只在树分了段时出）。 */
function say(uuid: string, body: string | Doc): unknown {
  const doc: Doc = typeof body === "string" ? { blocks: [{ t: "p", k: [body] }], segs: [] } : body;
  return {
    record: { agent: "claude", t: "reply", id: uuid, at: "2026-10-01T10:01:00Z", blocks: [{ type: "prose", doc, more: "" }], model: "m", autoReply: false },
  };
}

/** 运行表那一帧里的一项还没写字的样子：`frame` 照后端那样写上状态字与名字（`observe::runs` 出帧那一下写）。 */
type Bare = Omit<RunInfo, "status_text" | "label_text">;

function runsFrame(runs: Bare[]): FollowEvent {
  const dressed: RunInfo[] = runs.map((r) => ({ ...r, status_text: copyText(`runs.state.${r.state}`), label_text: r.label ?? copyText("beProfile.slot.agent") }));
  return { t: "runs", payload: { sid: "s1", runs: dressed, ended: [], groups: { running: [], recent: [], older: [] } } } satisfies FollowEvent;
}

function frame(runs: Bare[]): void {
  h.sink?.(runsFrame(runs));
}

async function settle(): Promise<void> {
  for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
}

async function open(): Promise<{ w: AgentWindow; root: HTMLElement }> {
  document.body.innerHTML = "";
  const root = document.createElement("div");
  const topbar = document.createElement("div");
  const main = document.createElement("main");
  const foot = document.createElement("div");
  root.append(topbar, main, foot);
  document.body.appendChild(root);
  const w = new AgentWindow("s1", "a1", "<local>", { topbar, main, foot });
  await w.start();
  await settle();
  return { w, root };
}

/** 台子的视口高（一维布局：时间线里一张卡 100 高，占位照它的内联高）。 */
const VIEW = 800;
/** 骨架索引的一行（第 `seq` 条：助手说的一段，建卡）。 */
const fact = (seq: number): Record<string, unknown> => ({ o: seq * 100, n: 100, t: "reply", dr: "card", ch: 40 });
/** 派出一个孙 agent 的那一条（调用 id `tool`）。 */
const agentCallRow = (tool: string): unknown => ({
  record: {
    agent: "claude",
    t: "reply",
    id: `call-${tool}`,
    at: "2026-10-01T10:02:00Z",
    blocks: [{ type: "tool_use", id: tool, name: "Spawn", input: {} }],
    model: "m",
    autoReply: false,
    cards: { [tool]: "agent" },
    runs: { [tool]: { label: "孙", kind: "Explore" } },
  },
});
/** `say` 交回的那一行里的记录（按偏移取回的那一形只要记录本身）。 */
const recordOf = (row: unknown): unknown => (row as { record: unknown }).record;

/**
 * 开一扇走骨架的窗：那个子运行有 `n` 条（第 0 条是派活那段话），索引要得到；时间线里的东西照一维布局量
 * （jsdom 没有布局：滚动容器的 rect 恒 `[0, VIEW]`，时间线里的孩子自上而下堆，卡 100 高、占位照内联高）。
 */
async function skeletonWindow(n: number, state: Bare["state"], before?: (w: AgentWindow) => void): Promise<{ root: HTMLElement; scroll: HTMLElement; body: HTMLElement }> {
  h.index = Array.from({ length: n }, (_, s) => fact(s));
  h.records = new Map(Array.from({ length: n }, (_, s) => [s, recordOf(s === 0 ? say("c0", "派活·开头") : say(`c${s}`, `第${s}条`))] as const));
  h.pages = [{ rows: [], more: true }];
  document.body.innerHTML = "";
  const root = document.createElement("div");
  const topbar = document.createElement("div");
  const main = document.createElement("main");
  const foot = document.createElement("div");
  root.append(topbar, main, foot);
  document.body.appendChild(root);
  const w = new AgentWindow("s1", "a1", "<local>", { topbar, main, foot });
  const scroll = root.querySelector<HTMLElement>(".session-viewer-stream")!;
  const body = (): HTMLElement | null => root.querySelector<HTMLElement>('[data-role="run-body"]');
  const heightOf = (e: Element): number => {
    const hh = (e as HTMLElement).style.height;
    return hh ? parseFloat(hh) : 100;
  };
  const total = (): number => [...(body()?.children ?? [])].reduce((a, c) => a + heightOf(c), 0);
  let top = 0;
  Object.defineProperty(scroll, "scrollTop", { configurable: true, get: () => top, set: (v: number) => (top = Math.max(0, Math.min(v, Math.max(0, total() - VIEW)))) });
  Object.defineProperty(scroll, "scrollHeight", { configurable: true, get: () => total() });
  Object.defineProperty(scroll, "clientHeight", { configurable: true, get: () => VIEW });
  const rect = (y: number, hh: number): DOMRect => ({ top: y, bottom: y + hh, height: hh, left: 0, right: 100, width: 100, x: 0, y }) as DOMRect;
  scroll.getBoundingClientRect = () => rect(0, VIEW);
  const orig = HTMLElement.prototype.getBoundingClientRect;
  HTMLElement.prototype.getBoundingClientRect = function (this: HTMLElement): DOMRect {
    const b = body();
    if (!b || this.parentElement !== b) return orig.call(this);
    let y = -top;
    for (const c of [...b.children]) {
      if (c === this) return rect(y, heightOf(c));
      y += heightOf(c);
    }
    return rect(0, 0);
  };
  onTestFinished(() => {
    HTMLElement.prototype.getBoundingClientRect = orig;
  });
  // 订上那一下后端先交此刻那一份运行表（窗口知道它在跑还是收场了，再读记录）。
  h.firstFrame = runsFrame([{ ...RUN, state }]);
  before?.(w);
  await w.start();
  await settle();
  await settle();
  await settle();
  return { root, scroll, body: body()! };
}

const RUN: Bare ={ run: "a1", label: "审交互", kind: "general-purpose", tool: "t1", state: "running", started_ms: T0, active_ms: T0 + 60_000 };

beforeEach(() => {
  vi.stubGlobal(
    "ResizeObserver",
    class {
      observe(): void {}
      unobserve(): void {}
      disconnect(): void {}
    },
  );
  Element.prototype.scrollIntoView = vi.fn() as unknown as Element["scrollIntoView"];
  h.sink = null;
  h.pages = [];
  h.index = null;
  h.records = new Map();
  h.firstFrame = null;
  h.rangeFail = false;
  h.titles = [];
  h.opened = [];
  h.emitted = [];
  vi.useRealTimers();
});

describe("agent 窗口", () => {
  it("系统标题 ＝ 标签 · 状态 · 会话 · 机器（本机也带，称呼照那台成品的名字），状态变了跟着改；收场 ⇒ 说明 ＋ 报错原话 ＋ 结束线", async () => {
    noteMachine(LOCAL, { name: "这台（夹具）", offlineSaid: "" });
    h.pages = [{ rows: [brief("查一下"), say("c1", "先读代码")] }, { rows: [] }];
    const { root } = await open();
    frame([RUN]);
    await settle();
    expect(h.titles.at(-1)).toBe(`审交互 · ${copyText("runs.state.running")} · 主会话 · 这台（夹具）`);
    expect(root.querySelector('[data-role="new-content"]')?.hasAttribute("hidden")).toBe(true);
    frame([
      {
        ...RUN,
        state: "failed",
        why: "reported",
        error: "API Error: 529",
        started_text: "核心·10:00 起",
        facts: [{ text: "核心·用时 2m" }],
        explain: { line: { text: "核心·失败说明" } },
        end: { head: "核心·失败", sub: { text: "核心·交回 {dur}", from: Date.now() - 6 * 60_000 } },
      },
    ]);
    await settle();
    expect(h.titles.at(-1)).toBe(`审交互 · ${copyText("runs.state.failed")} · 主会话 · 这台（夹具）`);
    // 事实 · 说明 · 结束线都照抄运行表写好的字（会走的钟那一截按此刻填），界面不按 `state` 挑字。
    expect(root.textContent).toContain(["核心·10:00 起", "核心·用时 2m"].join(copyText("kit.text.sep")));
    expect(root.textContent).toContain("核心·失败说明");
    expect(root.textContent).not.toContain(copyText("agentWindow.why.failed"));
    expect(root.querySelector("pre")?.textContent).toBe("API Error: 529");
    expect(root.textContent).toContain("核心·交回 6m");
  });

  it("在等工具 ⇒ 说明照写好的那一句（等了多久按此刻填）；运行表没给说明 ⇒ 不出说明", async () => {
    h.pages = [{ rows: [] }, { rows: [] }, { rows: [] }];
    const { root } = await open();
    frame([RUN]);
    await settle();
    expect(root.textContent).not.toContain("核心·等待说明");
    const at = Date.now() - 6 * 60_000;
    frame([{ ...RUN, waiting: "Bash", active_ms: at, explain: { line: { text: "核心·等 Bash · {dur}", from: at }, note: "核心·等待说明" } }]);
    await settle();
    expect(root.textContent).toContain("核心·等 Bash · 6m");
    expect(root.textContent).toContain("核心·等待说明");
  });

  it("派活那段话不是用户气泡：带抬头的框，抬头说是谁派的（父 agent 有 ⇒ 它的标签）", async () => {
    h.pages = [{ rows: [brief("查一下 tasks 浮层")] }, { rows: [] }];
    const { root } = await open();
    expect(root.querySelector(".card-user")).toBeNull();
    const box = root.querySelector('[data-role="brief"]');
    expect(box?.textContent).toContain("查一下 tasks 浮层");
    expect(box?.textContent).toContain(copyText("agentWindow.brief.fromMain"));
    frame([{ run: "p1", label: "父", state: "running" }, { ...RUN, parent: "p1" }]);
    await settle();
    expect(root.querySelector('[data-role="brief"]')?.textContent).toContain(copyText("agentWindow.brief.fromAgent", { parent: "父" }));
  });

  it("它派出的 agent：一排小片，点了开那个孙 agent 自己的窗口", async () => {
    h.pages = [{ rows: [] }, { rows: [] }];
    const { root } = await open();
    frame([{ ...RUN, kids: ["g1"] }, { run: "g1", label: "孙", state: "done", parent: "a1" }, { run: "x9", label: "别人的", state: "running" }]);
    await settle();
    const chips = [...root.querySelectorAll<HTMLButtonElement>("button[data-run]")];
    expect(chips.map((c) => c.dataset.run)).toEqual(["g1"]);
    chips[0].click();
    await settle();
    expect(h.opened).toEqual([expect.objectContaining({ sessionId: "s1", run: "g1" })]);
  });

  it("往上翻了不拽人：新内容到了 ⇒ 底下出「↓ 新内容」；回到底部 ⇒ 收起", async () => {
    h.pages = [{ rows: [say("c1", "一")] }, { rows: [say("c2", "二")] }];
    const { root } = await open();
    const scroll = root.querySelector<HTMLElement>(".session-viewer-stream")!;
    Object.defineProperty(scroll, "scrollHeight", { configurable: true, value: 2000 });
    Object.defineProperty(scroll, "clientHeight", { configurable: true, value: 500 });
    scroll.scrollTop = 100;
    scroll.dispatchEvent(new Event("scroll"));
    frame([RUN]);
    await settle();
    const pill = root.querySelector<HTMLElement>('[data-role="new-content"]')!;
    expect(pill.hidden).toBe(false);
    expect(scroll.scrollTop).toBe(100);
    scroll.scrollTop = 1500;
    scroll.dispatchEvent(new Event("scroll"));
    expect(pill.hidden).toBe(true);
  });

  it("公式是后端排好的画单，开窗当场画、不交给 IO 等滚进视口（几百轮的子运行，每张卡挂着都要逐帧算交叉）", async () => {
    const seen: Array<{ root: Element | null; els: Element[] }> = [];
    class FakeIO {
      private readonly mine: { root: Element | null; els: Element[] };
      constructor(_cb: IntersectionObserverCallback, opts: IntersectionObserverInit = {}) {
        this.mine = { root: (opts.root as Element | null) ?? null, els: [] };
        seen.push(this.mine);
      }
      observe(el: Element): void {
        this.mine.els.push(el);
      }
      unobserve(): void {}
      disconnect(): void {}
    }
    vi.stubGlobal("IntersectionObserver", FakeIO);
    try {
      const m = { w: 900, h: 800, d: 0, items: [{ t: "g" as const, f: "Math-Italic", u: 0x61, x: 0, y: 800, s: 1000 }] };
      h.pages = [{ rows: [brief("查一下"), say("c1", { blocks: [{ t: "p", k: ["改好了："] }, { t: "math", tex: "a^2", m }], segs: [] })] }, { rows: [] }];
      const { root } = await open();
      const block = root.querySelector<HTMLElement>("[data-math=display]");
      expect(block?.querySelector("svg text")?.textContent, "开窗就画好了").toBe("a");
      expect(seen.flatMap((x) => x.els).some((el) => el.contains(block)), "那张卡不该交给 IO 等着").toBe(false);
    } finally {
      vi.unstubAllGlobals();
    }
  });

  it("进来停在哪：收场的停在最上（从派活那段话读起），在跑的不动（跟着长）", async () => {
    for (const [state, want] of [["done", 0], ["running", 1500]] as const) {
      h.pages = [{ rows: [brief("查一下"), say("c1", "一")] }, { rows: [] }];
      const { root } = await open();
      const scroll = root.querySelector<HTMLElement>(".session-viewer-stream")!;
      scroll.scrollTop = 1500;
      frame([{ ...RUN, state }]);
      await settle();
      expect(scroll.scrollTop, state).toBe(want);
    }
  });

  it("孙 agent 回到这扇窗：派出它的那张卡闪一下；卡还没读到 ⇒ 读到了再闪", async () => {
    const agentCall = {
      record: {
        agent: "claude",
        t: "reply",
        id: "c9",
        at: "2026-10-01T10:02:00Z",
        blocks: [{ type: "tool_use", id: "t9", name: "Spawn", input: {} }],
        model: "m",
        autoReply: false,
        cards: { t9: "agent" },
        runs: { t9: { label: "孙", kind: "Explore" } },
      },
    };
    h.pages = [{ rows: [] }, { rows: [agentCall] }];
    const { w, root } = await open();
    w.showCard("t9");
    expect(root.querySelector('[data-role="run-card"]')).toBeNull();
    frame([RUN]);
    await settle();
    expect(root.querySelector('[data-role="run-card"]')?.classList.contains("search-hit-flash")).toBe(true);
  });

  it("★ 收场的长运行：一趟续读读满几页还没完 ⇒ 人滚到底附近就从读到的地方接着读，读得到最后一页；人在上面时不抢着读", async () => {
    // 收场的运行不再来运行表变更：后半段只能靠人往下翻时接着读。
    h.pages = [...Array.from({ length: 16 }, (_, i) => ({ rows: [say(`c${i}`, `第${i + 1}页`)], more: true })), { rows: [say("c16", "第十七页")] }];
    document.body.innerHTML = "";
    const root = document.createElement("div");
    const topbar = document.createElement("div");
    const main = document.createElement("main");
    const foot = document.createElement("div");
    root.append(topbar, main, foot);
    document.body.appendChild(root);
    const w = new AgentWindow("s1", "a1", "<local>", { topbar, main, foot });
    const scroll = root.querySelector<HTMLElement>(".session-viewer-stream")!;
    Object.defineProperty(scroll, "scrollHeight", { configurable: true, value: 5000 });
    Object.defineProperty(scroll, "clientHeight", { configurable: true, value: 500 });
    await w.start();
    await settle();
    frame([{ ...RUN, state: "done" }]);
    await settle();
    await settle();
    expect(scroll.scrollTop, "收场的停在最上").toBe(0);
    expect(root.textContent, "人在最上：不抢着往下读").not.toContain("第十七页");
    scroll.scrollTop = 4500;
    scroll.dispatchEvent(new Event("scroll"));
    await settle();
    await settle();
    expect(root.textContent).toContain("第十七页");
  });

  it("★ 收场的长运行：接着读的那一页没读到 ⇒ 人再滚到底附近还会再读，不就此停在半截", async () => {
    h.pages = [...Array.from({ length: 8 }, (_, i) => ({ rows: [say(`c${i}`, `第${i + 1}页`)], more: true })), { rows: [], fail: true }, { rows: [say("c9", "最后一页")] }];
    document.body.innerHTML = "";
    const root = document.createElement("div");
    const topbar = document.createElement("div");
    const main = document.createElement("main");
    const foot = document.createElement("div");
    root.append(topbar, main, foot);
    document.body.appendChild(root);
    const w = new AgentWindow("s1", "a1", "<local>", { topbar, main, foot });
    const scroll = root.querySelector<HTMLElement>(".session-viewer-stream")!;
    Object.defineProperty(scroll, "scrollHeight", { configurable: true, value: 5000 });
    Object.defineProperty(scroll, "clientHeight", { configurable: true, value: 500 });
    await w.start();
    await settle();
    scroll.scrollTop = 4500;
    scroll.dispatchEvent(new Event("scroll"));
    await settle();
    expect(root.textContent).toContain(copyText("runs.timeline.failed"));
    expect(root.textContent).not.toContain("最后一页");
    scroll.dispatchEvent(new Event("scroll"));
    await settle();
    await settle();
    expect(root.textContent).toContain("最后一页");
  });

  it("★ 按视口取：收场的 200 条与 800 条运行开窗，建出来的卡一样多、都不过 60，建的是开头那几条；滚到底读到最后一条", async () => {
    const built: number[] = [];
    for (const n of [200, 800]) {
      const { root, scroll, body } = await skeletonWindow(n, "done");
      const cards = body.querySelectorAll("[data-id]").length;
      built.push(cards);
      expect(root.textContent, `${n} 条：派活那段话画着`).toContain("派活·开头");
      expect(root.textContent, `${n} 条：最后一条不在页里`).not.toContain(`第${n - 1}条`);
      scroll.scrollTop = scroll.scrollHeight - VIEW;
      scroll.dispatchEvent(new Event("scroll"));
      await settle();
      await settle();
      expect(root.textContent, `${n} 条：滚到底读到最后一条`).toContain(`第${n - 1}条`);
      expect(body.querySelectorAll("[data-id]").length, `${n} 条：滚到底之后建过的卡仍有上界`).toBeLessThanOrEqual(60);
    }
    expect(built[0], "卡数不随条数涨").toBe(built[1]);
    expect(built[0]).toBeGreaterThan(0);
    expect(built[0]).toBeLessThanOrEqual(60);
  });

  it("★ 按视口取：在跑的开窗建的是尾巴；长了 3 条 ⇒ 人在底部当场画出来，人在上面只接成占位、滚回底部才画", async () => {
    const { root, scroll, body } = await skeletonWindow(300, "running");
    expect(root.textContent, "尾巴画着").toContain("第299条");
    expect(root.textContent, "开头不建").not.toContain("派活·开头");
    const grow = (from: number): void => {
      for (let s = from; s < from + 3; s++) {
        h.index!.push(fact(s));
        h.records.set(s, recordOf(say(`c${s}`, `第${s}条`)));
      }
    };
    scroll.scrollTop = scroll.scrollHeight - VIEW;
    grow(300);
    frame([{ ...RUN, state: "running", active_ms: T0 + 120_000 }]);
    await settle();
    await settle();
    expect(root.textContent, "人在底部 ⇒ 新那 3 条画出来").toContain("第302条");
    scroll.scrollTop = 0;
    scroll.dispatchEvent(new Event("scroll"));
    await settle();
    grow(303);
    frame([{ ...RUN, state: "running", active_ms: T0 + 180_000 }]);
    await settle();
    await settle();
    expect(root.textContent, "人在上面 ⇒ 不建卡").not.toContain("第305条");
    expect(body.querySelectorAll("[data-id]").length).toBeLessThanOrEqual(60);
    scroll.scrollTop = scroll.scrollHeight - VIEW;
    scroll.dispatchEvent(new Event("scroll"));
    await settle();
    await settle();
    expect(root.textContent, "滚回底部 ⇒ 画出来").toContain("第305条");
  });

  it("★ 按视口取：一段正文没取到 ⇒ 那一句挂在时间线那一段后面（不夹进卡与占位之间），再滚到那里取到了 ⇒ 画出来、那一句摘掉", async () => {
    h.rangeFail = true;
    const { root, scroll, body } = await skeletonWindow(300, "running");
    const err = root.querySelector<HTMLElement>(".block-agent-error");
    expect(err?.textContent).toContain(copyText("runs.timeline.failed"));
    expect(body.contains(err), "不在按行号排的那一段里").toBe(false);
    expect(root.textContent).not.toContain("第299条");
    scroll.scrollTop = scroll.scrollHeight - VIEW;
    scroll.dispatchEvent(new Event("scroll"));
    await settle();
    await settle();
    expect(root.textContent).toContain("第299条");
    expect(root.querySelector(".block-agent-error"), "取到了 ⇒ 摘掉").toBeNull();
  });

  it("★ 按视口取：要滚到的派出卡还没落地 ⇒ 落地了再闪；派出卡照运行表标状态", async () => {
    const { root } = await skeletonWindow(300, "running", (w) => {
      h.records.set(299, recordOf(agentCallRow("t9")));
      w.showCard("t9");
    });
    const card = root.querySelector<HTMLElement>('[data-role="run-card"]');
    expect(card, "派出卡落地了").not.toBeNull();
    expect(card!.classList.contains("search-hit-flash"), "落地了再闪").toBe(true);
  });

  it("回到派出它的地方：主会话派的 ⇒ 交主窗口滚到那张派出卡", async () => {
    h.pages = [{ rows: [] }, { rows: [] }];
    const { root } = await open();
    frame([RUN]);
    await settle();
    const back = [...root.querySelectorAll("button")].find((b) => b.textContent === copyText("agentWindow.back.label"))!;
    back.click();
    await settle();
    expect(h.emitted).toContainEqual(["show-run-card", { sessionId: "s1", tool: "t1", in: null }]);
  });
});
