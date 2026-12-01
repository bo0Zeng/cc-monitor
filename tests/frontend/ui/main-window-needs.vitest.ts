/**
 * 主窗口的标签页栏 · 「需手动」：一个会话读成什么、谁在等你、去哪答（会话头见 `session-head-face.vitest.ts`，抽屉终端页见 `terminal-page-drawer.vitest.ts`）。
 *
 * - `session-face.ts`：状态点 · 状态句 · peek 都照那台的脸；需手动（脸说不在等了 ⇒ 手上那份当场不认）；
 * - `needs-book.ts`：「需手动」的账问后端（各台 `sessions-needs` 整份，本机 `sessions-needs-merge` 合一份 ＋ 总数），界面不排不数；
 * - 标签页栏：「需手动 N」只在 N ≥ 1 时出、点它开浮层（浮层本身见 `needs-panel.vitest.ts`）、`Ctrl+J` 跳等得最久的；机器离线条（`{machine} 离线 · N 会话状态不明`）＋［重新连接］；
 * - 窗口标题（消息流底部的答题块另见 `answer-block.vitest.ts`）。
 *
 * 夹具只造结构（sid · 路径 · 占位工具名），不采会话正文。
 */
import { describe, it, expect, vi, beforeEach } from "vitest";
import { TabStore } from "../../../src/frontend/ui/features/sessions/tab-store";

/** `needs-book.ts` 经 `callTyped` 问：那一条换成手上的假的，别处照真的。 */
const typed = vi.hoisted(() => ({ fake: null as ((...a: unknown[]) => Promise<unknown>) | null }));
vi.mock("../../../src/frontend/ui/ipc/chan-caller", async (orig) => {
  const real = await orig<typeof import("../../../src/frontend/ui/ipc/chan-caller")>();
  return { ...real, callTyped: (...a: unknown[]) => (typed.fake ? typed.fake(...a) : (real.callTyped as (...b: unknown[]) => Promise<unknown>)(...a)) };
});
import { noteMachine } from "../../../src/frontend/ui/ipc/chan-caller";
import { TabBarView, type TabBarViewHost } from "../../../src/frontend/ui/features/sessions/tab-bar-view";
import type { TabBarPrefs } from "../../../src/frontend/ui/features/sessions/tab-bar-prefs";
import type { Tab } from "../../../src/frontend/ui/features/sessions/tab-model";
import type { Needs } from "../../../src/frontend/ui/features/sessions/session-reads";
import type { MachineState } from "../../../src/frontend/ui/generated/MachineState";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { goldenFace, liveFace } from "../../test-support/session-faces";
import { abbrOf, dotOf, needsOf, nextNeedsStep, peekLine, stateLine, stateWord } from "../../../src/frontend/ui/features/sessions/session-face";
import { NeedsBook } from "../../../src/frontend/ui/features/sessions/asks/needs-book";
import { fakeNeedsBook, listOf, sessionItem } from "../../test-support/needs-fake";
import { NeedsTitle } from "../../../src/frontend/ui/features/sessions/asks/needs-bar";
import { attachBlocked, frontBlocked } from "../../../src/frontend/ui/features/sessions/face-can";
import { buildApiErrorCard } from "../../../src/frontend/ui/features/sessions/record/cards/api-error";
import { fmtDur } from "../../../src/frontend/ui/duration-format";
import { copyText } from "../../../src/frontend/ui/copy-table";
import type { Row } from "../../../src/frontend/ui/features/sessions/tab-drop";

/** 替身组表的栏：还没读到 `bar` 那一形（开着的照开的先后、都在顶层）。 */
const flatRows = (store: TabStore): Row[] => store.orderedIds.map((sid) => ({ kind: "tab", sid, origin: store.tabs.get(sid)?.origin ?? "", gid: null, indent: 0 }));


const NOW = Date.parse("2026-10-05T12:00:00Z");

function tab(sid: string, over: Partial<Tab> = {}): Tab {
  return {
    sessionId: sid,
    title: sid,
    background: false,
    bgName: null,
    label: null,
    projectDir: `/w/${sid}`,
    face: liveFace("working", true),
    pinned: false,
    group: null,
    origin: LOCAL,
    forkedLine: null,
    writers: [],
    unreadSaid: null,
    autoAnswer: null,
    autoAnswerChoices: [],
    askEnd: null,
    backgroundWork: null,
    pending: [],
    lastSay: null,
    ...over,
  } as unknown as Tab;
}

/** 在等人：那台的脸。 */
const waiting = { face: liveFace("needs_you") };
/** 在等的那一份：从 `sinceMs` 起等（那台的钟）。 */
const approve = (sinceMs: number | null = NOW - 120_000): Needs => {
  return { kind: "approve", tool: "Bash", call: "toolu_b", what: "rm -rf build/", text: copyText("beSession.needs.approve"), head: "核心·等批准 · Bash", headCode: "rm -rf build/", tone: "need", rank: 1, sinceMs, ask: null, manualText: "核心·只能在终端里答" };
};

/** 本机那台的成品（`machine-read` 那一份里的名字）：界面上「这台叫什么」照它。 */
const LOCAL_NAME = "workstation";

beforeEach(() => {
  document.body.innerHTML = "";
  noteMachine(LOCAL, { name: LOCAL_NAME, offlineSaid: "" });
});

describe("一个会话读成什么（session-face）：点 · 状态一句 · 悬停句都照抄那台的脸", () => {
  it("★ 点 · 短名 ＝ 脸上那两格；一张都还没收到 ⇒ 没有点 · 没有名字 · 没有那一句（界面不替那台拼一张）", () => {
    for (const k of ["live-working-plain", "live-idle", "reconnectable", "ended", "gone"] as const) {
      const f = goldenFace(k);
      expect([dotOf(tab("a", { face: f })), stateWord(tab("a", { face: f }))], k).toEqual([f.dot, f.name]);
    }
    const u = tab("u", { face: null, origin: "gpu-01" as never });
    expect([dotOf(u), stateWord(u), stateLine(u, NOW).text]).toEqual([null, null, ""]);
  });

  it("★ 在等的那一份只认脸上那一格：脸带 ⇒ 就是它；脸不带（已经答完 · 进程不在）⇒ 没有", () => {
    expect(needsOf(tab("a", { face: { ...liveFace("needs_you"), needs: approve() } }))?.kind).toBe("approve");
    expect(needsOf(tab("a", { face: liveFace("working") })), "已经答完：不留一条需手动").toBeNull();
    expect(needsOf(tab("a", { face: goldenFace("reconnectable") })), "可重连那一张：脸不带").toBeNull();
  });

  it("★ 状态一句只照脸：有会走的那一截 ⇒ 按此刻填（钟在走）；没有 ⇒ 脸上那一句；会话事实不参与；在等 ⇒ 琥珀", () => {
    const t = tab("a", { face: { ...liveFace("working"), line: "运行中 · 调用 Bash", clock: { text: "L · {dur}", from: NOW - 65_000 }, peek: "pytest" } });
    expect(stateLine(t, NOW)).toEqual({ text: "L · 1m", needs: false });
    expect(stateLine(t, NOW + 60_000).text, "钟在走").toBe("L · 2m");
    expect(stateLine(tab("b", { face: { ...liveFace("working"), line: "运行中 · 调用 Bash" } }), NOW).text).toBe("运行中 · 调用 Bash");
    expect(stateLine(tab("d", { face: goldenFace("ended") }), NOW).text).toBe(goldenFace("ended").line);
    expect(stateLine(tab("e", waiting), NOW).needs).toBe(true);
  });

  it("peek：脸上那一句；没有 ⇒ 不出", () => {
    expect(peekLine(tab("a", { face: { ...liveFace("working"), peek: "src/a.ts" } }))).toBe("src/a.ts");
    expect(peekLine(tab("b", { face: liveFace("idle") }))).toBeNull();
    expect(peekLine(tab("c", { face: goldenFace("ended") }))).toBeNull();
  });

  it("★ `Ctrl+J` 照合好的那一份走：当前就是 ⇒ 下一个、转回头；会话走完接计划项", () => {
    const order = ["e", "b", "c"];
    expect([nextNeedsStep(order, "a", null, 0), nextNeedsStep(order, "e", null, 0), nextNeedsStep(order, "c", null, 0), nextNeedsStep([], "a", null, 0)]).toEqual([{ sid: "e" }, { sid: "b" }, { sid: "e" }, null]);
    expect([nextNeedsStep(order, "c", null, 2), nextNeedsStep(order, null, 0, 2), nextNeedsStep(order, null, 1, 2)]).toEqual([{ plan: 0 }, { plan: 1 }, { sid: "e" }]);
  });

  it("★ 问后端：只问本机后端一次 `sessions-needs-merge {}`（它照自己的机器表问到各台），界面不交名单、不逐台问、不当信差；没问到的那台照后端说的记下；两列的数照核心各自的 `total`；推送连着来合成一问", async () => {
    vi.useFakeTimers();
    const asked: { origin: string; op: string; args: unknown }[] = [];
    const call = vi.fn(async (origin: string, op: string, args: unknown) => {
      asked.push({ origin, op, args });
      return { asks: { items: [], total: 2, head: "", sure: true }, manual: { items: [], total: 3, head: "", sure: true }, unreadable: [], down: [{ origin: "gpu-01", said: "gpu-01 后端未在运行", detail: "" }], ended: [], windowTitle: "" };
    });
    typed.fake = call as never;
    const book = new NeedsBook();
    await book.again();
    expect(asked, "只问本机后端那一条，不带名单").toEqual([{ origin: "<local>", op: "sessions-needs-merge", args: {} }]);
    expect([book.total("answerable"), book.total("manual")], "照后端合好的两列各自的数").toEqual([2, 3]);
    expect(book.offline()).toEqual([{ origin: "gpu-01", said: "gpu-01 后端未在运行" }]);
    asked.length = 0;
    book.poke();
    book.poke();
    await vi.advanceTimersByTimeAsync(400);
    expect(asked.map((x) => x.op), "连着来的两下合成一问").toEqual(["sessions-needs-merge"]);
    typed.fake = null;
    vi.useRealTimers();
  });

  it("窄窗两个字母取项目名（会话事实里后端切好的）里的字母；还没有项目名 ⇒ 照名字", () => {
    expect([abbrOf(tab("x", { projectName: "orders" })), abbrOf(tab("x", { projectName: "web-console" })), abbrOf(tab("x", { projectName: "数据集" }))]).toEqual(["or", "we", "数据"]);
    expect(abbrOf(tab("x", { projectDir: "/w/orders", projectName: null, label: "Fix bug" }))).toBe("fi");
  });

  it("时长一种写法：45s · 6m · 1h50m · 2h · 3d", () => {
    expect([45, 360, 6600, 7200, 3 * 86_400 + 5].map(fmtDur)).toEqual(["45s", "6m", "1h50m", "2h", "3d"]);
  });
});

/** 标签页栏台架：store 里摆好 tab，宿主全是替身；「需手动」的账里本机答的是在等的那几个（照 `ranked` 的先后；不给 ⇒ 条上的顺序）。 */
async function bar(tabs: Tab[], ranked?: string[]) {
  const store = new TabStore();
  for (const t of tabs) {
    store.tabs.set(t.sessionId, t);
    store.orderedIds.push(t.sessionId);
  }
  store.activeId = tabs[0]?.sessionId ?? null;
  const host = {
    refreshTabBar: vi.fn(),
    closeEndedIn: vi.fn(),
    closeTab: vi.fn(),
    switchTo: vi.fn(),
    answerAt: vi.fn(),
    pick: vi.fn(),
    isSelected: vi.fn().mockReturnValue(false),
    beginDrag: vi.fn(),
    takeSuppressedClick: vi.fn().mockReturnValue(false),
    beginGroupDrag: vi.fn(),
    takeSuppressedHeadClick: vi.fn().mockReturnValue(false),
    openMenu: vi.fn(),
    toggleSelect: vi.fn(),
    openMenuAt: vi.fn(),
    front: vi.fn(),
    fixMachine: vi.fn(),
  } satisfies TabBarViewHost;
  const el = document.createElement("div");
  document.body.appendChild(el);
  const view = new TabBarView(store, { collections: [], rows: () => flatRows(store) } as unknown as TabBarPrefs, el, host);
  const waits = ranked ?? tabs.filter((t) => needsOf(t) !== null).map((t) => t.sessionId);
  const needs = fakeNeedsBook({ [LOCAL]: listOf(waits.map((sid) => sessionItem(sid, needsOf(store.tabs.get(sid)!) ?? approve()))) });
  view.needs = { book: needs.book, login: vi.fn() };
  needs.book.subscribe(() => view.planNeedsChanged());
  view.refresh();
  await needs.book.again();
  return { view, host: host as TabBarViewHost & typeof host, store, el, needs };
}

describe("标签页栏：「需手动 N」与机器离线条", () => {
  it("★ 「需手动」只在有人等你时出、写数；点它开浮层、点那一行跳过去；行尾「等批准」换掉未读数", async () => {
    const r = await bar([tab("a"), tab("b", { face: { ...liveFace("needs_you"), needs: approve(NOW - 10_000) }, unreadSaid: "3" }), tab("c")]);
    const strip = r.el.querySelector<HTMLElement>(`.tab-needs[data-col="manual"]`)!;
    expect(strip.style.display).toBe("");
    expect(strip.querySelector(".tab-needs-count")?.textContent).toBe("1");
    const b = r.view.tabButtons.get("b")!;
    expect([b.needs.textContent, b.badge.textContent]).toEqual([copyText("beSession.needs.approve"), ""]);
    strip.click();
    document.querySelector<HTMLElement>('[data-row="session"]')!.click();
    expect(r.host.answerAt, "浮层里那一行 ⇒ 跳过去、焦点进答题块").toHaveBeenCalledWith("b");
    expect(r.host.switchTo).not.toHaveBeenCalled();
    // 答完了（那台重问回来不在等了）⇒ 那一条收起，未读数回来。
    (r.store.tabs.get("b") as Tab).face = liveFace("working");
    r.needs.answers[LOCAL] = listOf([]);
    await r.needs.book.again();
    r.view.refresh();
    expect(strip.style.display).toBe("none");
    expect(b.badge.textContent).toBe("3");
  });

  it("★ 悬停「需手动」不再开菜单（并进点开的那个浮层）；下一个需手动照旧直接跳后端排在最前的、不开浮层", async () => {
    vi.useFakeTimers();
    try {
      const r = await bar([tab("a", { face: { ...liveFace("needs_you"), needs: approve(NOW - 10_000) } }), tab("b", { face: { ...liveFace("needs_you"), needs: approve(NOW - 60_000) } })], ["b", "a"]);
      const strip = r.el.querySelector<HTMLElement>(`.tab-needs[data-col="manual"]`)!;
      strip.dispatchEvent(new Event("mouseenter"));
      vi.advanceTimersByTime(2_000);
      expect(document.querySelector('[role="menu"]'), "悬停不开").toBeNull();
      expect(document.querySelector('[role="dialog"]'), "悬停不开").toBeNull();
      r.needs.asked.length = 0;
      await r.view.nextNeeds("manual");
      expect(r.needs.asked, "跳之前先重问一回").toEqual([LOCAL]);
      expect(r.host.answerAt).toHaveBeenCalledWith("b");
      expect(document.querySelector('[role="dialog"]'), "Ctrl+J 不开浮层").toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it("★ 数 ＝ 后端合好的 total：合回 5、条上只有一个在等 ⇒ 入口写 5（界面不自己加）", async () => {
    const store = new TabStore();
    const t = tab("a", { face: { ...liveFace("needs_you"), needs: approve() } });
    store.tabs.set("a", t);
    store.orderedIds.push("a");
    const el = document.createElement("div");
    document.body.appendChild(el);
    const view = new TabBarView(store, { collections: [], rows: () => flatRows(store) } as unknown as TabBarPrefs, el, (await bar([])).host);
    const needs = fakeNeedsBook({ [LOCAL]: listOf([sessionItem("a", approve())]) }, (m) => ({ asks: { items: [], total: 0, head: "", sure: true }, manual: { items: m.flatMap((x) => x.list.items.map((item) => ({ origin: x.origin, item }))), total: 5, head: "核心·需手动那一句", sure: true }, unreadable: [], down: [], ended: [], windowTitle: "" }));
    view.needs = { book: needs.book, login: vi.fn() };
    needs.book.subscribe(() => view.planNeedsChanged());
    await needs.book.again();
    view.refresh();
    expect(el.querySelector(`.tab-needs[data-col="manual"] .tab-needs-count`)?.textContent).toBe("5");
    // 读屏念的是核心合好的头那一句（数说得准才带数、说不准就不带），出口不自己拼数。
    expect(el.querySelector(`.tab-needs[data-col="manual"]`)?.getAttribute("aria-label")).toBe("核心·需手动那一句");
  });

  it("★ 点标签上那颗「需手动」的点 ⇒ 跳过去、焦点进答题块；点标签别处 / 不在等的点 ⇒ 照常切", async () => {
    const r = await bar([tab("a"), tab("b", { face: { ...liveFace("needs_you"), needs: approve(NOW - 10_000) } })]);
    r.view.tabButtons.get("b")!.root.querySelector<HTMLElement>(".tab-dot")!.click();
    expect(r.host.answerAt).toHaveBeenCalledWith("b");
    r.view.tabButtons.get("a")!.root.querySelector<HTMLElement>(".tab-dot")!.click();
    expect(r.host.switchTo).toHaveBeenCalledWith("a");
    expect(r.host.answerAt).toHaveBeenCalledTimes(1);
  });

  it("★ 挂着的请求换了（挂上 · 答掉 · 只能在终端里答那一句变了）⇒ 摘要变、订阅者（答题块 · 窗口标题）重画；种类没变也算", async () => {
    const r = await bar([tab("a", { face: { ...liveFace("needs_you"), needs: approve(NOW - 10_000) } })]);
    const seen: unknown[] = [];
    r.store.subscribe((x) => seen.push(x));
    const n0 = seen.length;
    const t = r.store.tabs.get("a") as Tab;
    t.face = { ...t.face!, needs: { ...approve(NOW - 10_000), ask: { id: "ask-1" } as never, manualText: null } };
    r.store.notify();
    expect(seen.length, "ask 挂上").toBe(n0 + 1);
    t.face = { ...t.face!, needs: { ...approve(NOW - 10_000), ask: null, manualText: "核心·那一句" } };
    r.store.notify();
    expect(seen.length, "换成只能在终端里答").toBe(n0 + 2);
  });

  it("★ 一台离线、它上面一条会话都没有 ⇒ 栏底（列表下面）出那一行，带［重新连接］；第一个标签页不挪；连上了当场摘掉", async () => {
    const r = await bar([tab("a"), tab("b")]);
    const list = r.el.querySelector<HTMLElement>(".tab-list")!;
    const first = list.firstElementChild;
    const down = { name: "gpu-01", state: "down", offline: true, word: "核心·未连上", said: "核心·gpu-01 无应答", fixes: [{ fix: "retry", label: "核心·重新连接" }], strip: { tone: "offline", progress: false } } as unknown as MachineState;
    r.view.machineChanged("gpu-01", down);
    const row = r.el.querySelector<HTMLElement>(".machine-strip-row")!;
    expect(row.closest(".machine-strip")?.previousElementSibling, "机器条钉在列表下面").toBe(list);
    expect(list.firstElementChild, "第一个标签页的位置不变").toBe(first);
    row.querySelector<HTMLButtonElement>("button")!.click();
    expect(r.host.fixMachine).toHaveBeenCalledWith("gpu-01", "retry");
    expect(r.host.pick, "点机器条不算点在列表空白上").not.toHaveBeenCalled();
    r.view.machineChanged("gpu-01", { ...down, state: "up", offline: false, word: "", said: "", fixes: [], strip: undefined });
    expect(r.el.querySelector(".machine-strip-row")).toBeNull();
  });

  it("状态不明的行不当已结束画：虚线环、标题常色、行尾没有 ×（只右键能关）", async () => {
    // 那台断了、本机落成说不清的那一张：后端照样盖那台的名字（机器那一枚）。
    const r = await bar([tab("g1", { origin: "gpu-01" as never, face: { ...goldenFace("unseen"), machine: "gpu-01" } })]);
    const b = r.view.tabButtons.get("g1")!;
    expect(b.dot.dataset.state).toBe("unknown");
    expect([b.root.hasAttribute("data-unseen"), b.root.classList.contains("ended")]).toEqual([true, false]);
    expect(b.machine.textContent, "远端：标题前一个机器徽标（不再用方括号前缀）").toBe("gpu-01");
  });
});

describe("「需手动」· 窗口标题（消息流底部那一块见 answer-block.vitest.ts）", () => {
  it("★ 标题照抄核心合好的那一句（`NeedsMerged.windowTitle`）；变了才写", () => {
    const titles: string[] = [];
    const w = new NeedsTitle((t) => titles.push(t));
    w.observe(null);
    w.observe("t0");
    w.observe("t0");
    w.observe("t2");
    w.observe("t3");
    expect(titles).toEqual(["t0", "t2", "t3"]);
  });
});

describe("报错卡上去它的终端那两颗（拉前 · 在终端里打开，照 5.1.1）", () => {
  it("★ 拉前照 `frontBlocked`、在终端里打开照 `attachBlocked`：远端不在宿主里 ⇒ 只拉得了前；记录已不在 · 没有脸 ⇒ 都不出", () => {
    const both = (face: Tab["face"]): [boolean, boolean] => [frontBlocked(face) === null, attachBlocked(face) === null];
    expect(both(liveFace("working", true))).toEqual([true, true]);
    expect(both(liveFace("working", false)), "远端、不在任何宿主里：没有终端可接").toEqual([true, false]);
    expect(both(goldenFace("reconnectable"))).toEqual([true, true]);
    expect(both(goldenFace("gone"))).toEqual([false, false]);
    expect(both(null)).toEqual([false, false]);
  });

  it("报错卡摆出拉前 · 在终端里打开两颗（看不看得见由消息流根上的两个标记管）", () => {
    const card = buildApiErrorCard({ timeLabel: "02:10", title: "CARD-HEAD", text: "overloaded" });
    expect([...card.querySelectorAll<HTMLElement>(".api-error-acts [data-act]")].map((b) => [b.dataset.act, b.textContent])).toEqual([
      ["front", copyText("terminal.head.front")],
      ["attach", copyText("sessionHead.act.openTerm")],
    ]);
  });
});

// **接线判据**：「那台接上」（机器状态翻成连着）那一段在入口脚本里，没有 DOM 判据够得着 ⇒ 读源码。
// 那台断开又接上时，订着的 `changed {needs}` 收一格 `seen`（⇒ all ⇒ `needsBook.poke`）；起来那一批由 `onMachinesMoved` 的 `again` 问。
// 「接上」那一下再问一次就是两问（今天删掉之前就是两次）。
describe("那台接上 ⇒ 需手动只经订阅重问一次", () => {
  it("★ 主窗口主区（sessions-wiring.ts）的 onMachineUp 那一段不问需手动；`changed {needs}` 那一支照旧 poke", async () => {
    const { readFileSync } = await import("node:fs");
    const { resolve } = await import("node:path");
    const { REPO_ROOT } = await import("../../test-support/repo-root.ts");
    const main = readFileSync(resolve(REPO_ROOT, "src/frontend/ui/features/sessions/sessions-wiring.ts"), "utf8");
    const at = main.indexOf("onMachineUp((origin) => {");
    expect(at, "sessions-wiring.ts 里找不到 onMachineUp 那一段").toBeGreaterThan(-1);
    const body = main.slice(at, main.indexOf("\n  });", at));
    expect(body).not.toMatch(/needsBook\.(again|poke)\(/);
    expect(main.split("needsBook.poke();").length - 1).toBe(1);
  });
});

// **接线判据**：命令面板里会话那一格在 sessions-wiring.ts 现拼（没有 DOM 判据够得着）⇒ 读源码：会话行进哪一组只问账（`columnOf`），拼命令那一段不读 `waiting`。
describe("命令面板的会话分组照账的两列", () => {
  it("★ buildCommands 里会话行的 group 照 `needsBook.columnOf`，不看 `waiting`", async () => {
    const { readFileSync } = await import("node:fs");
    const { resolve } = await import("node:path");
    const { REPO_ROOT } = await import("../../test-support/repo-root.ts");
    const main = readFileSync(resolve(REPO_ROOT, "src/frontend/ui/features/sessions/sessions-wiring.ts"), "utf8");
    const at = main.indexOf("const buildCommands = ");
    expect(at, "sessions-wiring.ts 里找不到 buildCommands").toBeGreaterThan(-1);
    // 剥掉行注释再比（注释里照常写得出 `waiting`）。
    const body = main.slice(at, main.indexOf("\n  };", at)).replace(/\/\/.*$/gm, "");
    expect(body).toMatch(/group: g/);
    expect(body).toMatch(/const g = needsBook\.columnOf\(/);
    expect(body).not.toMatch(/waiting/);
  });
});

// 窗口标题起步就是产品名：三份入口 HTML 的 <title> 与壳 / 需手动那一路设的基础标题同字（不写死别的产品名）。
describe("入口 HTML 的 <title> == 窗口的基础标题", () => {
  it("index · settings · viewer 三份都是 needs.windowTitle.base", async () => {
    const { readFileSync } = await import("node:fs");
    const { resolve } = await import("node:path");
    const { REPO_ROOT } = await import("../../test-support/repo-root.ts");
    const got = ["index.html", "settings.html", "viewer.html"].map((f) => /<title>([^<]*)<\/title>/.exec(readFileSync(resolve(REPO_ROOT, f), "utf8"))?.[1]);
    expect(got).toEqual(Array(3).fill(copyText("needs.windowTitle.base")));
  });
});
