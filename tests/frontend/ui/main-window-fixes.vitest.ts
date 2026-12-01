// 主窗口的几处交互逻辑：输入法组字 · 弹层栈挡单键 · 确认框焦点 · 子 agent 时间线 · agent 面板原地更新。
// 行为口径：单键只在上面没有浮层 / 对话框 / 输入焦点时生效、模态只放行 Esc；组字中的 Enter 归输入法；
// 危险确认默认焦点在「取消」；实时更新不夺焦点、读失败不丢已显示的。
import { describe, it, expect, vi, beforeEach } from "vitest";
import { owned } from "../../test-support/owned-tab-manager.ts";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn().mockResolvedValue(undefined) }));
vi.mock("@tauri-apps/plugin-opener", () => ({ openPath: vi.fn().mockResolvedValue(undefined) }));
// TabManager 的重协作者换成空壳（流 · 时间线 · 分支折叠）；流记着「贴没贴底」与被强制贴底了几次。
const streams = vi.hoisted(() => ({ all: [] as { stuck: boolean; scrolled: number }[] }));
vi.mock("../../../src/frontend/ui/features/sessions/record/stream", () => ({
  MessageStream: class {
    contentElement = document.createElement("div");
    park(): void {}
    trailerElement = document.createElement("div");
    stuck = true;
    scrolled = 0;
    constructor(_root: HTMLElement) {
      streams.all.push(this);
    }
    get stuckToBottom(): boolean {
      return this.stuck;
    }
    insertNode(): void {}
    batchInsert(fn: () => void): void {
      fn();
    }
    scrollToBottom(): void {
      this.stuck = true;
      this.scrolled++;
    }
    dispose(): void {}
  },
}));
vi.mock("../../../src/frontend/ui/features/sessions/record/record-timeline", () => ({
  RecordTimeline: class {
    _seqs = new Set<number>();
    _maxSeq = -Infinity;
    constructor(_s: unknown) {}
    insert(e: { seq: number }): void {
      this._seqs.add(e.seq);
    }
    removeByElement(): void {}
    dispose(): void {}
    get size(): number {
      return this._seqs.size;
    }
    get maxSeq(): number {
      return this._maxSeq;
    }
  },
}));
vi.mock("../../../src/frontend/ui/features/sessions/record/tasks-panel", async (orig) => ({
  ...(await orig<typeof import("../../../src/frontend/ui/features/sessions/record/tasks-panel")>()),
  fetchSessionTasks: vi.fn().mockResolvedValue([]),
}));
// 子运行的记录按页读：判据换成假的那一页（`pages.load(from)`）。
const pages = vi.hoisted(() => ({ load: null as null | ((from: number) => Promise<unknown>), calls: 0 }));
vi.mock("../../../src/frontend/ui/features/sessions/record/record-reads", async (orig) => ({
  ...(await orig<typeof import("../../../src/frontend/ui/features/sessions/record/record-reads")>()),
  loadRunPage: (_o: unknown, _p: unknown, _w: unknown, from = 0) => {
    pages.calls++;
    return pages.load!(from);
  },
}));

import { CommandBarView } from "../../../src/frontend/ui/views/command-bar";
import { SessionFindPanel } from "../../../src/frontend/ui/features/sessions/history/views/session-find";
import { dispatcher, type OverlayHandle } from "../../../src/frontend/ui/keybindings/registry";
import { confirmDialog } from "../../../src/frontend/ui/kit/dialog";
import { TabManager, type Tab } from "../../../src/frontend/ui/features/sessions/tabs";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { announced, goldenFace } from "../../test-support/session-faces";
import { invoke } from "@tauri-apps/api/core";
import type { TabStore } from "../../../src/frontend/ui/features/sessions/tab-store";
import type { TabBarPrefs } from "../../../src/frontend/ui/features/sessions/tab-bar-prefs";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { RunTimeline } from "../../../src/frontend/ui/features/sessions/record/run-timeline";
import { buildAgentCard, markRunCard } from "../../../src/frontend/ui/features/sessions/record/cards/subagent";
import { REVEAL_RUN_EVENT } from "../../../src/frontend/ui/features/sessions/record/cards/speaker-bar";
import { AgentsPanel } from "../../../src/frontend/ui/features/sessions/agents-panel";
import { applyFacts } from "../../../src/frontend/ui/features/sessions/tab-session-facts";
import type { SessionFacts } from "../../../src/frontend/ui/features/sessions/session-reads";
import type { RunInfo } from "../../../src/frontend/ui/generated/RunInfo";
import type { BarRow } from "../../../src/frontend/ui/generated/sessions/BarRow";
import type { GroupsRead } from "../../../src/frontend/ui/generated/sessions/GroupsRead";
import { GroupBook } from "../../../src/frontend/ui/features/sessions/group-book";

/** 读 TabManager 的几处内部状态（判据只读，不经它改）。 */
type Inside = { store: TabStore; prefs: TabBarPrefs };
const inside = (tm: TabManager): Inside => tm as unknown as Inside;

function makeTabs(sids: readonly string[]): TabManager {
  const bar = document.createElement("div");
  const root = document.createElement("div");
  document.body.append(bar, root);
  const tm = owned(announced(new TabManager(bar, root)));
  for (const sid of sids) tm.ensureTab(sid, `/w/${sid}`, `/p/${sid}.jsonl`, LOCAL);
  return tm;
}

function key(target: EventTarget, init: KeyboardEventInit): KeyboardEvent {
  const e = new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init });
  target.dispatchEvent(e);
  return e;
}

beforeEach(() => {
  document.body.innerHTML = "";
});

describe("输入法组字时 Enter 归输入法", () => {
  it("命令面板：组字中的 Enter 不执行命令，组完的 Enter 才执行", () => {
    let ran = 0;
    const bar = new CommandBarView(() => [{ id: "x", title: "切到会话", run: () => ran++ }]);
    bar.open();
    const input = document.querySelector<HTMLInputElement>("[data-role=command-input]")!;
    key(input, { key: "Enter", isComposing: true });
    key(input, { key: "Enter", keyCode: 229 } as KeyboardEventInit);
    expect(ran).toBe(0);
    key(input, { key: "Enter" });
    expect(ran).toBe(1);
  });

  it("会话内查找：组字中的 Enter 不发查询", async () => {
    const search = vi.fn().mockResolvedValue({ available: true, reason: "", hits: [], total: 0 });
    const p = new SessionFindPanel({ search, jumpTo: () => null, unjumpableHint: "" });
    document.body.appendChild(p.el);
    p.open("search");
    const input = p.el.querySelector<HTMLInputElement>("input[type=search]")!;
    input.value = "qie";
    key(input, { key: "Enter", isComposing: true });
    await Promise.resolve();
    expect(search).not.toHaveBeenCalled();
    input.value = "切到";
    key(input, { key: "Enter" });
    await Promise.resolve();
    expect(search).toHaveBeenCalledTimes(1);
    p.close(); // 出弹层栈：别把一层看不见的面板留给后面的判据
  });
});

describe("弹层栈：上面有浮层 / 对话框时单键不落到底下的 tab 上", () => {
  const hits: string[] = [];
  const press = (code: string, mods: KeyboardEventInit = {}): void => {
    const t = document.activeElement ?? document.body;
    key(t, { code, key: code, ...mods });
  };
  beforeEach(() => {
    hits.length = 0;
    dispatcher.applyOverrides({});
    dispatcher.bind("tab.close-archived", () => hits.push("W"));
    dispatcher.bind("tab.jump-1", () => hits.push("1"));
    dispatcher.bind("app.toggle-history", () => hits.push("H"));
    dispatcher.bind("app.open-command-bar", () => hits.push("Ctrl+K"));
    dispatcher.start();
  });

  it("确认框（模态）开着：W / 1 / Ctrl+K 都不生效，只有 Esc；关掉之后照常", async () => {
    const p = confirmDialog({ title: "结束会话 x", action: "结束", danger: true });
    press("KeyW");
    press("Digit1");
    press("KeyK", { ctrlKey: true });
    expect(hits).toEqual([]);
    press("Escape");
    await expect(p).resolves.toBe(false);
    press("KeyW");
    expect(hits).toEqual(["W"]);
  });

  it("全屏视图（非模态）开着：单键不生效、带修饰键的照常、它自己声明的键放行；多选那一层不拦", () => {
    const full: OverlayHandle & { passes: readonly "app.toggle-history"[] } = {
      handleEsc: () => true,
      passes: ["app.toggle-history"],
    };
    dispatcher.pushOverlay(full);
    press("KeyW");
    press("Digit1");
    press("KeyK", { ctrlKey: true });
    press("KeyH");
    expect(hits).toEqual(["Ctrl+K", "H"]);
    dispatcher.popOverlay(full);
    hits.length = 0;
    const selection: OverlayHandle = { handleEsc: () => true, passes: "all" };
    dispatcher.pushOverlay(selection);
    press("Digit1");
    expect(hits).toEqual(["1"]);
    dispatcher.popOverlay(selection);
  });

  it("Esc 一次只关最上一层", () => {
    const closed: string[] = [];
    const a: OverlayHandle = { handleEsc: () => void closed.push("a") };
    const b: OverlayHandle = { handleEsc: () => void closed.push("b") };
    dispatcher.pushOverlay(a);
    dispatcher.pushOverlay(b);
    press("Escape");
    expect(closed).toEqual(["b"]);
    dispatcher.popOverlay(a);
    dispatcher.popOverlay(b);
  });
});

describe("W 关掉已结束的当前 tab：给 8 秒撤销，撤销 ⇒ 原位 · 原固定放回", () => {
  it("撤销放回原位并切回它；不撤销 ⇒ 到点才真关（交组的账「关掉」，取消固定由那台做）", () => {
    vi.useFakeTimers();
    try {
      const tm = makeTabs(["a", "b", "c"]);
      const st = inside(tm).store;
      const b = st.tabs.get("b") as Tab;
      b.face = goldenFace("ended");
      b.pinned = true;
      tm.switchTo("b");
      tm.closeActiveIfArchived();
      expect(st.orderedIds).toEqual(["a", "c"]);
      const toast = [...document.querySelectorAll("#kit-toast-stack > *")].find((t) =>
        t.textContent?.includes(copyText("tabBar.close.doneUnpinned", { title: b.title })),
      );
      expect(toast, "关了要说一句、带撤销").toBeTruthy();
      toast!.querySelector<HTMLButtonElement>("button")!.click();
      expect(st.orderedIds).toEqual(["a", "b", "c"]);
      expect(st.activeId).toBe("b");
      expect((st.tabs.get("b") as Tab).pinned).toBe(true);

      tm.closeActiveIfArchived();
      expect(b.pinned, "撤销期里还没真关").toBe(true);
      vi.advanceTimersByTime(8000);
      expect(st.tabs.has("b"), "到点 ⇒ 关闭做完").toBe(false);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("有分组时数字键 / ] [ / 关掉当前 tab 后的落点都按条上看到的顺序", () => {
  function grouped(): TabManager {
    const tm = makeTabs(["a", "b", "c", "d", "e"]);
    // 组的账那一份 `bar`：组落在第一个组员那一格 ⇒ 条上是 a e（组）b c d，不是到达的 a b c d e。
    const line = (sid: string, group?: string): BarRow => ({ is: "tab", origin: LOCAL, sid, indent: group ? 1 : 0, ...(group ? { group } : {}), pinned: false, face: goldenFace("live-idle-tmux"), facts: { title: sid, cwd: null, record: null, account: null, bg: false, at: null } });
    const read: GroupsRead = {
      groups: [{ id: "g", kind: "user", can: { rename: { can: "yes" }, dissolve: { can: "yes" }, nest: { can: "yes" } }, name: "G", title: "G", made: 1, named: 1, known: { is: "now" }, depth: 1, into: [], members: [], counts: [] }],
      pinned: [],
      machines: [],
      bar: [{ is: "group", id: "g", indent: 0, folded: false }, line("a", "g"), line("e", "g"), line("b"), line("c"), line("d")],
    };
    const book = new GroupBook(async () => read as never, 0);
    (book as unknown as { last: GroupsRead }).last = read;
    tm.attachGroups(book);
    return tm;
  }

  it("条上 a e b c d：2 ⇒ e；e 上 ] ⇒ b；d 上 ] ⇒ a；b 上 [ ⇒ e", () => {
    const tm = grouped();
    const st = inside(tm).store;
    tm.switchTo("c");
    tm.jumpToIndex(2);
    expect(st.activeId).toBe("e");
    tm.cycleActive(1);
    expect(st.activeId).toBe("b");
    tm.switchTo("d");
    tm.cycleActive(1);
    expect(st.activeId).toBe("a");
    tm.switchTo("b");
    tm.cycleActive(-1);
    expect(st.activeId).toBe("e");
  });

  it("关掉当前的 a ⇒ 落到条上它后面的 e", () => {
    const tm = grouped();
    const st = inside(tm).store;
    tm.switchTo("a");
    (st.tabs.get("a") as Tab).face = goldenFace("ended");
    tm.closeTab("a");
    expect(st.activeId).toBe("e");
  });
});

describe("说不清（那台暂时看不见）的 tab 不给恢复", () => {
  it("右键菜单里恢复置灰并说为什么；直接调恢复也不起，说一句", async () => {
    const tm = makeTabs(["u"]);
    const st = inside(tm).store;
    (st.tabs.get("u") as Tab).face = goldenFace("unseen");
    (tm as unknown as { menu: { open(e: MouseEvent, sid: string): void } }).menu.open(
      new MouseEvent("contextmenu", { clientX: 1, clientY: 1 }),
      "u",
    );
    const items = [...document.querySelectorAll<HTMLButtonElement>("[role^=menuitem]")];
    const resume = items.filter((b) => b.querySelector("[data-part=label]")?.textContent === copyText("history.row.resume"));
    expect(resume.length, "恢复那一项还在（置灰、第二行说为什么）").toBe(1);
    expect(resume[0].disabled).toBe(true);
    // 为什么灰 ＝ 脸上那一句（后端写的那台离线那一句，A2-17-3-2），界面不另取字。
    const face = goldenFace("unseen");
    expect(resume[0].querySelector("[data-part=why]")?.textContent).toBe(face.line);
    const actions = (tm as unknown as { actions: { resume(sid: string): Promise<void> } }).actions;
    await actions.resume("u");
    const why = face.can.resume.can === "no" ? face.can.resume.why : "";
    const said = [...document.querySelectorAll("#kit-toast-stack > *")].some((t) => t.textContent?.includes(why) && t.textContent?.includes(face.line));
    expect(said, "点了要有回应：说不清 ⇒ 不起、说一句").toBe(true);
    expect(vi.mocked(invoke).mock.calls.some(([, args]) => (args as { op?: string } | undefined)?.op === "session-open"), "不许交那台起").toBe(false);
  });
});

describe("tab 的悬停卡第一行是标题全名", () => {
  it("活着的普通 tab 也有卡（标题全名在第一行），已结束的状态句说已结束", () => {
    const tm = makeTabs(["a", "b"]);
    const st = inside(tm).store;
    (st.tabs.get("b") as Tab).face = goldenFace("ended");
    tm.switchTo("b");
    tm.switchTo("a");
    const bar = (tm as unknown as { bar: { hoverCard(sid: string): HTMLElement | null } }).bar;
    const cards = ["a", "b"].map((sid) => bar.hoverCard(sid)!);
    expect(cards.map((c) => c.firstElementChild?.textContent)).toEqual(["a", "b"].map((sid) => (st.tabs.get(sid) as Tab).title));
    expect(cards[1].querySelector(".tab-hover-state")?.textContent).toBe(copyText("sessionState.ended.tooltip"));
    // tab 不在了 ⇒ 不出卡。
    expect(bar.hoverCard("gone")).toBeNull();
  });
});

/** 一页子运行记录：从 `from` 起 `n` 条，每条渲染成写着自己序号的一张卡。 */
function page(from: number, n: number): unknown {
  return {
    run: "r",
    path: "/p/r.jsonl",
    end: from + n,
    more: false,
    rows: Array.from({ length: n }, (_, i) => ({ record: { t: "said", id: `r${from + i}`, i: from + i } })),
  };
}
const renderNum = (rec: unknown): { kind: "card"; element: HTMLElement } => {
  const el = document.createElement("div");
  el.className = "n";
  el.textContent = String((rec as { i: number }).i);
  return { kind: "card", element: el };
};
const nums = (root: HTMLElement): string[] => [...root.querySelectorAll(".n")].map((e) => e.textContent ?? "");

describe("子 agent 的时间线：读失败一次不丢之前显示过的", () => {
  it("读到 0 1 2 → 读失败（尾巴上一句错）→ 再读成 3 4 ⇒ 0..4 都在、错那句摘掉", async () => {
    let call = 0;
    const load = async (from: number) => {
      call++;
      if (call === 2) throw new Error("瞬时失败");
      return page(from, from === 0 ? 3 : 2) as never;
    };
    const t = new RunTimeline({ origin: LOCAL, parent: "x", which: { run: "r" }, load, render: renderNum });
    await t.refresh();
    await t.refresh();
    expect(nums(t.body)).toEqual(["0", "1", "2"]);
    expect(t.body.querySelector(".block-agent-error")).not.toBeNull();
    await t.refresh();
    expect(nums(t.body)).toEqual(["0", "1", "2", "3", "4"]);
    expect(t.body.querySelector(".block-agent-error")).toBeNull();
  });
});

describe("子 agent 的时间线：回退掉的那几条按那份记录的主线外清单折起来", () => {
  it("读到第一页 ⇒ 问一次那份记录的清单；清单里那几张卡折成一段，之后续读来的不再问", async () => {
    const asked: string[] = [];
    const load = async (from: number) => page(from, from === 0 ? 4 : 1) as never;
    const t = new RunTimeline({
      origin: LOCAL,
      parent: "x",
      which: { run: "r" },
      load,
      render: renderNum,
      branch: async (path) => (asked.push(path), { off: ["r1", "r2"], runs: [{ at: 0, n: 2, said: "×2" }] }),
    });
    await t.refresh();
    await t.refresh();
    expect(asked).toEqual(["/p/r.jsonl"]);
    const wrap = t.body.querySelector(".branch-fold-wrap");
    expect(wrap, "清单里那两条该折成一段").not.toBeNull();
    expect(nums(wrap as HTMLElement)).toEqual(["1", "2"]);
    expect(nums(t.body)).toEqual(["0", "1", "2", "3", "4"]);
  });
});

describe("消息流里的派出卡：点卡头 ⇒ 交宿主开那个子运行的窗口（带运行 / 工具调用 id）", () => {
  it("还没对上是哪个子运行 ⇒ 带工具调用 id；对上了 ⇒ 带运行", () => {
    const card = buildAgentCard("tool1", "Task", { label: "扫目录", kind: "Explore" });
    document.body.appendChild(card);
    const got: unknown[] = [];
    document.addEventListener(REVEAL_RUN_EVENT, (e) => got.push((e as CustomEvent).detail));
    const head = card.querySelector("button")!;
    head.click();
    markRunCard(card, { run: "r", state: "running", status_text: "核心·在跑" });
    head.click();
    expect(got).toEqual([
      { run: undefined, tool: "tool1" },
      { run: "r", tool: "tool1" },
    ]);
  });
});

describe("agent 面板：运行表每来一帧不整表重建", () => {
  it("同一份再来 ⇒ 一个节点都不换；状态变了 ⇒ 行原地改字，键盘焦点留着；点一行交宿主开它的窗口", () => {
    const opened: string[] = [];
    const p = new AgentsPanel();
    p.host = {
      open: (_sid, run) => opened.push(run),
      isOpen: () => false,
      liveOf: () => null,
    };
    document.body.append(p.summaryElement, p.pageElement);
    const run = (id: string, state: string): RunInfo => ({ run: id, state, label: id, kind: "Explore", tool: `t-${id}` }) as never;
    // 运行表那一份：三组是后端写好的（最近动过的在前）。
    const both = { runs: [run("r1", "running"), run("r2", "running")], groups: { running: ["r2", "r1"], recent: [], older: [] } };
    p.setSession("s", both);
    const rowOf = (id: string) => p.pageElement.querySelector<HTMLElement>(`.agent-row[data-run="${id}"]`)!;
    rowOf("r2").click(); // 开 r2 的窗口
    expect(opened).toEqual(["r2"]);
    const r1 = rowOf("r1");
    r1.focus();
    p.setSession("s", { ...both });
    expect(rowOf("r1")).toBe(r1);
    expect(document.activeElement).toBe(r1);
    p.setSession("s", { runs: [run("r1", "done"), run("r2", "running")], groups: { running: ["r2"], recent: ["r1"], older: [] } });
    expect(rowOf("r1"), "状态变了：同一个行节点原地改").toBe(r1);
    expect(document.activeElement, "键盘焦点还在那一行").toBe(r1);
    expect(r1.classList.contains("agent-done")).toBe(true);
  });
});

describe("切走再切回一个 tab：回到离开时的位置", () => {
  it("往上翻着看的不拽到底；切走时贴着底的照样贴底", async () => {
    const tm = makeTabs(["a", "b"]);
    const st = inside(tm).store;
    const sa = st.tabs.get("a")!.stream as unknown as { stuck: boolean; scrolled: number };
    const sb = st.tabs.get("b")!.stream as unknown as { stuck: boolean; scrolled: number };
    // 回位推到下一帧、贴底的第二帧再落一次（`tabs.ts::switchTo`）⇒ 帧钟换成假的，排着的帧都跑完了再判。
    vi.useFakeTimers({ toFake: ["requestAnimationFrame", "cancelAnimationFrame"] });
    try {
      const frames = () => vi.runAllTimers();
      tm.switchTo("b");
      frames();
      sa.stuck = false; // a 里往上翻着
      const a0 = sa.scrolled;
      const b0 = sb.scrolled;
      tm.switchTo("a");
      frames();
      expect(sa.scrolled, "往上翻着的不许被拽到底").toBe(a0);
      tm.switchTo("b");
      frames();
      expect(sb.scrolled, "贴着底的照样贴底").toBeGreaterThan(b0);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("上下文那一格：状态栏与监控板照抄同一份核心成品", () => {
  const facts = (limit: number, limitFrom: "relay" | "assumed"): SessionFacts => ({
    agent: "claude",
    startedBy: null,
    startedByText: null,
    childrenText: null,
    children: [],
    touchedFiles: [],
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
    mcp: [],
    background: null,
    autoAnswer: null,
    autoAnswerChoices: [],
    askEnd: null,
    usage: {
      model: "claude-opus-5-5",
      limit,
      percent: limitFrom === "assumed" ? null : 35,
      contextText: limitFrom === "assumed" ? "核心·350k" : "核心·35%",
      contextTone: "plain",
      promptTokensText: "核心·350k",
      limitText: "核心·1M",
      limitFromText: limitFrom === "assumed" ? null : "核心·中转",
    },
  });
  it("判得出：监控板那一格照抄核心的字与百分比；状态栏拿到的是同一份成品", () => {
    const tm = makeTabs(["a"]);
    const t = inside(tm).store.tabs.get("a") as Tab;
    applyFacts(t, facts(1_000_000, "relay"));
    expect(tm.snapshotSessions()[0].context).toEqual({ text: "核心·35%", tone: "plain", percent: 35 });
    (tm as unknown as { publishActive(): void }).publishActive();
    expect(tm.active.get().usage?.contextText).toBe("核心·35%");
  });
  it("判不出（assumed）：核心没给百分比，两处照抄只写用了多少的那个字", () => {
    const tm = makeTabs(["a"]);
    const t = inside(tm).store.tabs.get("a") as Tab;
    applyFacts(t, facts(1_000_000, "assumed"));
    expect(tm.snapshotSessions()[0].context).toEqual({ text: "核心·350k", tone: "plain", percent: null });
    (tm as unknown as { publishActive(): void }).publishActive();
    expect(tm.active.get().usage?.percent).toBeNull();
  });
});
