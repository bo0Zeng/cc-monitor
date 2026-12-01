/**
 * 会话隐藏 · 桌面界面：界面只照帧上那一格 `hidden: {by, said} | null` 画（形状是后端生成的类型），不判。
 *
 * - 推帧主题「会话隐藏」那一格（`body {hidden}`）到了就挪；
 * - 隐藏是组的账里 `kind = hidden` 那一组：照普通组那一套画（组头计数 · 收展 · 组的菜单照 `can` · 关闭组里已结束的 · 拖进拖出），
 *   隐藏的会话画在它里面（压过普通组），结束了留着；隐藏的在等人「需手动」照样数、Ctrl+J 照样到；
 * - 右键 / 批量「隐藏」交 `sessions-batch move`（组记录取组的账里那一组的）、撤销交回包那几问；推帧到了才挪，撤销期里原位放回；
 * - 会话头「由 X 启动」「子会话 N」读会话事实那两格；
 * - 设置：行为页「显示分身会话」那一格整条没了；机器页两行交 `childTab` · `bgTab`。
 *
 * 夹具只造结构（sid · 路径 · 后端那一句的占位），不采会话正文。
 */
import { fakeNeedsBook, listOf, sessionItem } from "../../test-support/needs-fake";
import faces from "../../__fixtures__/session-face.golden.json";
import type { SessionFace } from "../../../src/frontend/ui/generated/SessionFace";
import { describe, it, expect, vi, beforeEach } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/event", () => ({ emit: vi.fn(async () => {}), listen: vi.fn(async () => () => {}) }));
vi.mock("../../../src/frontend/ui/terminal-front", () => ({ terminalFrontAvailable: vi.fn(() => false) }));
vi.mock("../../../src/frontend/ui/machine-prefs", () => ({ readPrefs: vi.fn(), setPrefs: vi.fn() }));
vi.mock("../../../src/frontend/ui/features/sessions/history/history-reads", () => ({ annotate: vi.fn(async () => ({ entry: {}, prev_title: null })) }));

import { TabStore } from "../../../src/frontend/ui/features/sessions/tab-store";
import { TabBarView, type TabBarViewHost } from "../../../src/frontend/ui/features/sessions/tab-bar-view";
import type { TabBarPrefs } from "../../../src/frontend/ui/features/sessions/tab-bar-prefs";
import type { Tab } from "../../../src/frontend/ui/features/sessions/tab-model";
import type { Needs, SessionFacts } from "../../../src/frontend/ui/features/sessions/session-reads";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { goldenFace, liveFace } from "../../test-support/session-faces";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { hiddenMove, hiddenPushed, lineageOf, NO_LINEAGE, type SessionHidden } from "../../../src/frontend/ui/features/sessions/session-hidden";
import { TabBarPrefs as RealPrefs } from "../../../src/frontend/ui/features/sessions/tab-bar-prefs";
import { GroupBook } from "../../../src/frontend/ui/features/sessions/group-book";
import type { GroupsRead } from "../../../src/frontend/ui/generated/sessions/GroupsRead";
import type { GroupRead } from "../../../src/frontend/ui/generated/sessions/GroupRead";
import type { BarRow } from "../../../src/frontend/ui/generated/sessions/BarRow";
import type { HereGroup } from "../../../src/frontend/ui/generated/sessions/HereGroup";
import { TabHide, type TabHideHost } from "../../../src/frontend/ui/features/sessions/tab-hide";
import type { SessionsBatchReply } from "../../../src/frontend/ui/generated/files/SessionsBatchReply";
import type { SessionsOp } from "../../../src/frontend/ui/generated/files/SessionsOp";
import type { SessionItem } from "../../../src/frontend/ui/generated/files/SessionItem";
import { applyFacts } from "../../../src/frontend/ui/features/sessions/tab-session-facts";
import { SessionHead } from "../../../src/frontend/ui/features/sessions/session-head";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { REPO_ROOT } from "../../test-support/repo-root";
import { stripComments } from "../../test-support/strip-comments";
import { behaviorIn } from "../../../src/frontend/ui/behavior";
import { CONFIG_KEY_OWNERS } from "../../../src/frontend/ui/config";
import { readPrefs, setPrefs } from "../../../src/frontend/ui/machine-prefs";
import { machineLaunchRows } from "../../../src/frontend/ui/features/machines/settings/machine-launch-rows";
import { openBatchMenu, type TabBatchHost } from "../../../src/frontend/ui/features/sessions/launch/tab-batch-menu";
import { TabMenu, type TabMenuHost } from "../../../src/frontend/ui/features/sessions/tab-menu";
import type { TabSessionActions } from "../../../src/frontend/ui/features/sessions/tab-session-actions";
import { copyTableEntries } from "../../test-support/copy-table-files";

const LIVE_FACE = faces["live-idle"] as SessionFace;
const ENDED_FACE = faces.ended as SessionFace;

/** 会话头那两颗（换模型 · 切权限档）这里不看：什么都不做的那一份。 */
const NO_SWITCHING = { active: () => null, facts: () => new Promise<never>(() => {}), send: vi.fn(), unavailable: () => null, reread: vi.fn(), toast: vi.fn() };

const NOW = Date.parse("2026-10-14T12:00:00Z");
const BG: SessionHidden = { by: "bg", said: "后端那一句·分身" };
const SELF: SessionHidden = { by: "self", said: "后端那一句·单个" };
const approve = (): Needs => ({ kind: "approve", tool: "Bash", call: "toolu_b", what: "占位命令", text: copyText("beSession.needs.approve"), head: "核心·等批准", headCode: null, tone: "need", rank: 1, sinceMs: 60_000, ask: null, manualText: "核心·只能在终端里答" });

function tab(sid: string, over: Partial<Tab> = {}): Tab {
  return {
    sessionId: sid,
    title: sid,
    background: false,
    bgName: null,
    label: `名-${sid}`,
    projectDir: `/w/${sid}`,
    face: liveFace("working"),
    pinned: false,
    group: null,
    hidden: null,
    lineage: NO_LINEAGE,
    origin: LOCAL,
    forkedFromSessionId: null,
    writers: [],
    unreadSaid: null,
    autoAnswer: null,
    autoAnswerChoices: [],
    askEnd: null,
    backgroundWork: null,
    pending: [],
    lastSay: null,
    touchedFiles: new Set(),
    usage: null,
    retries: new Map(),
    ...over,
  } as unknown as Tab;
}

/** 隐藏组的 id 故意不是后端那个保留字：界面只照组的账里 `kind = hidden` 那一组认它。 */
const HID = "组账里的隐藏组";
const yes = { can: "yes" } as const;
const FIXED = "W-常驻的组";

function group(id: string, over: Partial<GroupRead> = {}): GroupRead {
  return { id, kind: "user", can: { rename: yes, dissolve: yes, nest: yes }, name: `N-${id}`, title: `N-${id}`, made: 1, named: 1, known: { is: "now" }, depth: 1, into: [], members: [], counts: [], ...over };
}
const member = (sid: string, origin: string = LOCAL) => ({ origin, sid, pinned: false, face: LIVE_FACE, facts: { title: sid, cwd: null, record: null, account: null, bg: false, at: null } });

/** 组的账：普通组 g1（组员 a · b）＋ 隐藏组（后端排最后、`can` 两格都不能、组头计数后端数好）。 */
function groupsRead(gs: GroupRead[] = [group("g1", { members: [member("a"), member("b")] }), group(HID, { kind: "hidden", can: { rename: { can: "no", why: FIXED }, dissolve: { can: "no", why: FIXED }, nest: { can: "no", why: FIXED } }, made: 0, named: 0, counts: [{ dot: "needs-you", n: 1, word: "W-需手动", text: "T-需手动 1" }] })]): GroupsRead {
  return { groups: gs, pinned: [], machines: [], bar: [] };
}

/** 真的 `TabBarPrefs` ＋ 组的账替身（`read` 为 `null` ＝ 组的账还没到）。 */
async function bar(tabs: Tab[], read: GroupsRead | null = groupsRead()) {
  const store = new TabStore();
  for (const t of tabs) {
    store.tabs.set(t.sessionId, t);
    store.orderedIds.push(t.sessionId);
  }
  store.activeId = tabs[0]?.sessionId ?? null;
  const calls: Array<[string, unknown]> = [];
  const book = new GroupBook(async (_origin, cmd, req) => {
    calls.push([cmd, req]);
    if (cmd === "groups-read") return (read === null ? null : { ...read, bar: layOf(read.groups, store) }) as never;
    return { results: [], said: "S", failed: false, lines: [], copyDetail: "", windows: [], undo: [] } as never;
  }, 0);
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
  let view: TabBarView | null = null;
  const prefsHost = { refreshTabBar: () => view?.refresh(), createSkeletonTab: vi.fn(), resumeTab: vi.fn(async () => {}), streamElOf: () => null, hide: vi.fn(), unhide: vi.fn() };
  const prefs = new RealPrefs(store, prefsHost);
  view = new TabBarView(store, prefs, el, host);
  await prefs.loadCollections();
  if (read !== null) {
    prefs.attachBook(book);
    await book.again();
  }
  view.refresh();
  /** 那台推了 `changed {groups}`：组的账重读一次（这份替身的 `bar` 照此刻每个 tab 那一格隐藏重摆）。 */
  const reread = async (): Promise<void> => {
    await book.again();
    view?.refresh();
  };
  return { view, host, store, el, prefs, calls, prefsHost, reread };
}

/**
 * 替身后端摆的栏（`face_core::bar::lay` 那几条里判据要的）：隐藏的（`Tab.hidden`）只进隐藏组、隐藏组恒在最后、缺省收着；
 * 不然进头一个列着它的普通组；组落在它第一个组员那一格；别的照开的先后散在顶层。
 */
function layOf(gs: readonly GroupRead[], store: TabStore): BarRow[] {
  const hid = gs.find((g) => g.kind === "hidden")?.id;
  const placed = (t: Tab): string | undefined => (t.hidden != null ? hid : gs.find((g) => g.kind !== "hidden" && g.members.some((m) => m.sid === t.sessionId))?.id);
  const line = (t: Tab, group?: string): BarRow => ({ is: "tab", origin: t.origin, sid: t.sessionId, indent: group === undefined ? 0 : 1, ...(group !== undefined ? { group } : {}), pinned: t.pinned, face: t.face ?? LIVE_FACE, facts: { title: t.title, cwd: null, record: null, account: null, bg: false, at: null } });
  const tabs = store.orderedIds.map((sid) => store.tabs.get(sid)!);
  const out: BarRow[] = [];
  const seen = new Set<string>();
  const emit = (gid: string): void => {
    seen.add(gid);
    out.push({ is: "group", id: gid, indent: 0, folded: gid === hid });
    for (const t of tabs) if (placed(t) === gid) out.push(line(t, gid));
  };
  for (const t of tabs) {
    const gid = placed(t);
    if (gid === undefined) out.push(line(t));
    else if (gid !== hid && !seen.has(gid)) emit(gid);
  }
  if (hid !== undefined && tabs.some((t) => placed(t) === hid)) emit(hid);
  return out;
}

type Bar = Awaited<ReturnType<typeof bar>>;
const hiddenRow = (el: HTMLElement): HTMLElement | null => el.querySelector<HTMLElement>(".tab-hidden");
const groupOf = (r: Bar, gid: string): HTMLElement | null => r.view.groupParts(gid)?.wrap ?? null;
const rowSids = (r: Bar, inHidden: boolean): string[] =>
  [...r.view.tabButtons].filter(([, b]) => r.el.contains(b.root) && (b.root.closest(".tab-hidden") !== null) === inHidden).map(([sid]) => sid);
const menuItem = (label: string): HTMLElement | undefined =>
  [...document.body.querySelectorAll<HTMLElement>("[role^=menuitem]")].find((x) => x.querySelector("[data-part=label]")?.textContent?.startsWith(label));
const REC: HereGroup = { id: HID, name: `N-${HID}`, made: 0, named: 0 };

beforeEach(() => {
  document.body.innerHTML = "";
  vi.clearAllMocks();
});

describe("推帧主题「会话隐藏」：那一格到了就挪", () => {
  const LAUNCH: SessionHidden = { by: "launch", said: "后端那一句·命令行" };

  it("★ 一批里每格 `{key: 会话, body: {hidden}}`（后端写的那一形）按会话落；`hidden: null` ＝ 不隐藏了；没 key 的不收", () => {
    const got = hiddenPushed({ cells: [{ key: "a", rev: null, body: { hidden: BG } }, { key: "b", rev: null, body: { hidden: null } }, { key: "c", rev: null, body: { hidden: LAUNCH } }, { key: null, rev: null, body: { hidden: SELF } }], all: false });
    expect([...got]).toEqual([["a", BG], ["b", null], ["c", LAUNCH]]);
  });

  it("★ 收到那一帧 ⇒ 换上那一格；组的账推来那一份 ⇒ 挪进隐藏组（压过它在 g1 里的位置）；再来一帧 `null` ⇒ 回到 g1", async () => {
    const r = await bar([tab("a"), tab("b"), tab("c")]);
    const hider = new TabHide(r.store, r.prefs, { send: vi.fn(), say: vi.fn(), failed: vi.fn(), refreshTabBar: () => r.view.refresh() });
    const push = async (hidden: SessionHidden | null): Promise<void> => {
      for (const [sid, h] of hiddenPushed({ cells: [{ key: "b", rev: null, body: { hidden } }], all: false })) hider.land(sid, h);
      await r.reread();
    };
    expect(groupOf(r, "g1")!.contains(r.view.tabButtons.get("b")!.root)).toBe(true);
    await push(LAUNCH);
    expect(rowSids(r, true)).toEqual(["b"]);
    expect(groupOf(r, "g1")!.contains(r.view.tabButtons.get("b")!.root), "只画在一处").toBe(false);
    await push(null);
    expect(rowSids(r, true)).toEqual([]);
    expect(groupOf(r, "g1")!.contains(r.view.tabButtons.get("b")!.root), "回到它的普通组").toBe(true);
  });

  it("★ 隐藏这一套的界面代码里没有绕过生成类型的转换（`as unknown as`）：主题名 · 补丁 · 偏好两格 · 读回的偏好都照生成物", () => {
    for (const f of ["src/frontend/ui/features/sessions/session-hidden.ts", "src/frontend/ui/features/sessions/session-hidden-cmds.ts", "src/frontend/ui/features/machines/settings/machine-launch-rows.ts", "src/frontend/ui/features/sessions/tab-hide.ts"]) {
      expect(stripComments(readFileSync(resolve(REPO_ROOT, f), "utf8"), "ts"), f).not.toContain("as unknown as");
    }
  });
});

describe("标签栏：隐藏是组的账里 `kind = hidden` 那一组，照普通组那一套画", () => {
  it("★ 隐藏的画在隐藏组里（压过 g1）、结束了也留着；隐藏组排在栏的最后、名字是组的账给的、缺省收着；格去掉了 ⇒ 回到 g1", async () => {
    const r = await bar([tab("a"), tab("b", { hidden: BG }), tab("c", { hidden: SELF }), tab("d", { hidden: SELF, face: goldenFace("ended") }), tab("e")]);
    const row = hiddenRow(r.el)!;
    expect(row).toBe(groupOf(r, HID));
    expect(row.querySelector(".tab-group-name")?.textContent).toBe(`N-${HID}`);
    expect(r.el.querySelector(".tab-list")!.lastElementChild, "在栏的最后").toBe(row);
    expect(rowSids(r, true).sort(), "结束了的也在（不自动关）").toEqual(["b", "c", "d"]);
    expect(rowSids(r, false).sort()).toEqual(["a", "e"]);
    expect(row.classList.contains("is-collapsed"), "缺省收着").toBe(true);
    for (const id of ["b", "c", "d"]) Object.assign(r.store.tabs.get(id) as Tab, { hidden: null });
    await r.reread();
    expect(hiddenRow(r.el), "栏上隐藏组里一条都不剩 ⇒ 组头不画（`bar` 只摆有标签的组）").toBeNull();
    expect(groupOf(r, "g1")!.contains(r.view.tabButtons.get("b")!.root)).toBe(true);
  });

  it("★ 组的账没到 ⇒ 隐藏的不在栏里（不知道画进哪一组）", async () => {
    const r = await bar([tab("a"), tab("b", { hidden: SELF })], null);
    expect(r.view.tabButtons.has("b")).toBe(false);
    expect(rowSids(r, false)).toEqual(["a"]);
  });

  it("★ 组头画后端数好的计数；组的菜单：改名 · 解散照 `can` 灰着、说那一句；点名字不进改名；普通组照常", async () => {
    const r = await bar([tab("a"), tab("b", { hidden: SELF })]);
    const head = groupOf(r, HID)!.querySelector<HTMLElement>(".tab-group-head")!;
    expect(head.textContent).toContain("T-需手动 1");
    head.querySelector<HTMLElement>(".tab-group-name")!.click();
    expect(head.querySelector("input"), "不能改名 ⇒ 点名字不出输入框").toBeNull();
    head.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    for (const label of [copyText("rsFilewinWriteops.label.rename"), copyText("tabMenu.group.dissolve")]) {
      const item = menuItem(label) as HTMLButtonElement;
      expect(item.disabled, label).toBe(true);
      expect(item.querySelector("[data-part=why]")?.textContent, label).toBe(FIXED);
    }
    document.body.querySelectorAll("[role=menu]").forEach((m) => m.remove());
    groupOf(r, "g1")!.querySelector<HTMLElement>(".tab-group-head")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    expect((menuItem(copyText("rsFilewinWriteops.label.rename")) as HTMLButtonElement).disabled).toBe(false);
  });

  it("★ 「关闭组里已结束的（n）」在隐藏组里照样有、点了交宿主；× 隐藏组员与普通组员一样只交关掉（`dismiss`），都不出组", async () => {
    const r = await bar([tab("a", { face: goldenFace("ended") }), tab("d", { hidden: SELF, face: goldenFace("ended") })]);
    groupOf(r, HID)!.querySelector<HTMLElement>(".tab-group-head")!.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    menuItem(copyText("sessionState.closeEnded.inGroup", { n: 1 }))!.click();
    expect(r.host.closeEndedIn).toHaveBeenCalledWith(HID);
    r.calls.length = 0;
    r.prefs.forgetClosed(r.store.tabs.get("d")!);
    r.prefs.forgetClosed(r.store.tabs.get("a")!);
    await Promise.resolve();
    expect(r.calls.filter(([c]) => c === "groups-write").map(([, q]) => q)).toEqual([
      { op: "dismiss", items: [{ machine: LOCAL, sid: "d" }] },
      { op: "dismiss", items: [{ machine: LOCAL, sid: "a" }] },
    ]);
    expect(r.calls.filter(([c]) => c === "sessions-batch"), "不出组").toEqual([]);
  });

  it("★ 「移到组 ▸」列的组里没有隐藏组；隐藏组的组头不起整组拖，组员照起拖（拖进拖出同普通组）", async () => {
    const r = await bar([tab("a"), tab("b", { hidden: SELF })]);
    expect(r.prefs.joinable().map((c) => c.id)).toEqual(["g1"]);
    for (const gid of [HID, "g1"]) groupOf(r, gid)!.querySelector<HTMLElement>(".tab-group-head")!.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
    expect(r.host.beginGroupDrag.mock.calls.map((c) => c[1])).toEqual(["g1"]);
    r.view.tabButtons.get("b")!.root.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, button: 0 }));
    expect(r.host.beginDrag.mock.calls.map((c) => c[1])).toEqual(["b"]);
  });

  it("★ 拖进 · 拖出隐藏组同普通组：只交组的账 `bar_move`（进出隐藏组那一格后端照这台的规则写），交完不先挪", async () => {
    const r = await bar([tab("a"), tab("b", { hidden: SELF }), tab("c")]);
    r.calls.length = 0;
    void r.prefs.barMove({ is: "tabs", items: [{ machine: LOCAL, sid: "a" }] }, { is: "into", group: HID });
    void r.prefs.barMove({ is: "tabs", items: [{ machine: LOCAL, sid: "b" }] }, { is: "top" });
    await Promise.resolve();
    expect(r.calls.map(([c, q]) => [c, (q as { op?: string }).op])).toEqual([["groups-write", "bar_move"], ["groups-write", "bar_move"]]);
    expect([r.store.tabs.get("a")!.group, r.store.tabs.get("b")!.group], "推来那一份之前不挪").toEqual(["g1", HID]);
    expect(r.prefsHost.hide).not.toHaveBeenCalled();
  });

  it("窄栏：点隐藏组的组头 ⇒ 一列菜单列它的组员", async () => {
    const r = await bar([tab("a"), tab("b", { hidden: SELF }), tab("c", { hidden: BG })]);
    document.body.dataset.tabBar = "folded";
    try {
      groupOf(r, HID)!.querySelector<HTMLElement>(".tab-group-head")!.click();
      expect([...document.body.querySelectorAll("[role^=menuitem] [data-part=label]")].map((x) => x.textContent)).toEqual(["b", "c"]);
    } finally {
      delete document.body.dataset.tabBar;
    }
  });

  it("★ 隐藏的会话在等人（答不了的那一种）：「需手动」照样数它、「下一个需手动」照样跳过去", async () => {
    const r = await bar([tab("a"), tab("b", { hidden: BG, face: { ...liveFace("needs_you"), needs: approve() } })]);
    // 那台的整份里照样有它（隐藏不影响需手动：后端那一侧列它，`sessions-needs` 判据管）。
    const needs = fakeNeedsBook({ [LOCAL]: listOf([sessionItem("b", approve())]) });
    r.view.needs = { book: needs.book, login: vi.fn() };
    needs.book.subscribe(() => r.view.planNeedsChanged());
    await needs.book.again();
    const strip = r.el.querySelector<HTMLElement>(`.tab-needs[data-col="manual"]`)!;
    expect(strip.style.display).toBe("");
    expect(strip.querySelector(".tab-needs-count")?.textContent).toBe("1");
    await r.view.nextNeeds("manual");
    expect(r.host.answerAt).toHaveBeenCalledWith("b");
  });

  it("点组头收 / 展（同普通组，记进 `tabBar.collapsed`）；收着时数字键走不到里面的，展开了走得到", async () => {
    const r = await bar([tab("x"), tab("b", { hidden: SELF })], groupsRead([group(HID, { kind: "hidden" })]));
    expect(r.view.navOrder()).toEqual(["x"]);
    expect(r.view.visibleOrder(), "需手动 · 多选的顺序含它").toEqual(["x", "b"]);
    hiddenRow(r.el)!.querySelector<HTMLElement>(".tab-group-head")!.click();
    r.view.refresh();
    expect(hiddenRow(r.el)!.classList.contains("is-collapsed")).toBe(false);
    expect(r.view.navOrder()).toEqual(["x", "b"]);
  });

  it("悬停卡写后端那一句", async () => {
    const r = await bar([tab("a"), tab("b", { hidden: BG })]);
    expect(r.view.hoverCard("b")?.textContent).toContain(BG.said);
  });
});

describe("隐藏 / 取消隐藏：交的命令 · 撤销 · 推帧到了才挪", () => {
  const same = (a: unknown, b: unknown): boolean => JSON.stringify(a) === JSON.stringify(b);
  const INTO_HIDDEN = hiddenMove(REC, true);
  const OUT_OF_HIDDEN = hiddenMove(REC, false);
  function rig(tabs: Tab[]) {
    const store = new TabStore();
    for (const t of tabs) {
      store.tabs.set(t.sessionId, t);
      store.orderedIds.push(t.sessionId);
    }
    store.activeId = tabs[0].sessionId;
    const prefs = {
      hiddenGroup: vi.fn((): HereGroup | null => REC),
      stamp: vi.fn(),
    };
    /** 本机后端那一批的替身：默认每项都成了；进隐藏那一批的撤销 ＝ 出隐藏那一问。 */
    const answer = (op: SessionsOp, items: readonly SessionItem[]): SessionsBatchReply => ({
      results: items.map((i) => ({ machine: i.machine, sid: i.sid, outcome: "done", why: null, said: null, copyDetail: "", title: `名-${i.sid}`, session: null })),
      said: `S-${typeof op === "string" ? op : same(op, INTO_HIDDEN) ? "hide" : same(op, OUT_OF_HIDDEN) ? "unhide" : "start"}`,
      failed: false,
      lines: [],
      copyDetail: "",
      windows: [],
      undo: same(op, INTO_HIDDEN) ? [{ op: OUT_OF_HIDDEN, items: [...items] }] : [],
    });
    const said: { reply: SessionsBatchReply; undo?: { run: () => void; settle: () => void } }[] = [];
    const host = {
      send: vi.fn(async (op: SessionsOp, items: readonly SessionItem[]): Promise<SessionsBatchReply> => answer(op, items)),
      say: vi.fn((reply: SessionsBatchReply, undo?: { run: () => void; settle: () => void }) => void said.push({ reply, undo })),
      failed: vi.fn(),
      refreshTabBar: vi.fn(),
    } satisfies TabHideHost;
    const h = new TabHide(store, prefs as unknown as TabBarPrefs, host);
    return { h, host, store, prefs, said, answer };
  }
  const item = (sid: string): SessionItem => ({ machine: LOCAL, sid });
  const flushAll = (): Promise<void> => new Promise((x) => setTimeout(x, 0));

  it("★ 隐藏一个：交本机后端一条 `hide`、照回包出那一条（带［撤销］）、栏上先不挪；撤销把回包里那几问原样交回", async () => {
    const r = rig([tab("a"), tab("b")]);
    r.h.hide(["b"]);
    await flushAll();
    expect(r.host.send.mock.calls).toEqual([[INTO_HIDDEN, [item("b")]]]);
    expect(r.said.map((s) => s.reply.said)).toEqual(["S-hide"]);
    expect(r.store.tabs.get("b")!.hidden, "界面不先挪：等推帧").toBeNull();
    r.said[0].undo!.run();
    await flushAll();
    expect(r.host.send.mock.calls.at(-1), "撤销交的是回包写好的那一问").toEqual([OUT_OF_HIDDEN, [item("b")]]);
  });

  it("★ 撤销照回包里的那几问逐个交（后端照各自改之前那一格分好）；撤销没成 ⇒ 照那一份回包说", async () => {
    const r = rig([tab("a"), tab("b")]);
    const undo: SessionsBatchReply["undo"] = [{ op: OUT_OF_HIDDEN, items: [item("a")] }, { op: "pin", items: [item("b")] }];
    r.host.send.mockResolvedValueOnce({ ...r.answer(INTO_HIDDEN, [item("a"), item("b")]), undo });
    r.h.hide(["a", "b"]);
    await flushAll();
    r.host.send.mockImplementation(async (op, items) => (same(op, OUT_OF_HIDDEN) ? { ...r.answer(op, items), said: "S-撤销没成", failed: true } : r.answer(op, items)));
    r.said[0].undo!.run();
    await flushAll();
    expect(r.host.send.mock.calls.slice(1)).toEqual([[OUT_OF_HIDDEN, [item("a")]], ["pin", [item("b")]]]);
    expect(r.said.map((s) => s.reply.said)).toEqual(["S-hide", "S-撤销没成"]);
  });

  it("批量隐藏：已经隐藏的不交；一批一条", async () => {
    const r = rig([tab("a"), tab("b"), tab("c", { hidden: SELF })]);
    r.h.hide(["a", "b", "c"]);
    await flushAll();
    expect(r.host.send.mock.calls).toEqual([[INTO_HIDDEN, [item("a"), item("b")]]]);
    expect(r.said).toHaveLength(1);
  });

  it("★ 一项都没成（回包没有撤销那几问）⇒ 照回包说、不带［撤销］（A2-17-7-3）", async () => {
    const r = rig([tab("a"), tab("b")]);
    r.host.send.mockResolvedValueOnce({ ...r.answer("stop", [item("b")]), said: "S-没成", failed: true });
    r.h.hide(["b"]);
    await flushAll();
    expect(r.said.map((s) => [s.reply.said, s.undo])).toEqual([["S-没成", undefined]]);
  });

  it("★ 批量取消隐藏：交 `unhide`；都成了不另出声，有没成的 ⇒ 照回包那一条（没有撤销）", async () => {
    const r = rig([tab("a", { hidden: SELF }), tab("b", { hidden: SELF })]);
    r.h.unhide(["a", "b"]);
    await flushAll();
    expect(r.host.send.mock.calls).toEqual([[OUT_OF_HIDDEN, [item("a"), item("b")]]]);
    expect(r.said).toEqual([]);
    r.host.send.mockResolvedValueOnce({ ...r.answer(OUT_OF_HIDDEN, [item("a")]), said: "S-没成", failed: true });
    r.h.unhide(["a"]);
    await flushAll();
    expect(r.said.map((s) => [s.reply.said, s.undo])).toEqual([["S-没成", undefined]]);
  });

  it("本机后端问不到 ⇒ 一条没交成（点名那一条）", async () => {
    const r = rig([tab("a"), tab("b")]);
    r.host.send.mockRejectedValueOnce(new Error("gone"));
    r.h.hide(["b"]);
    await flushAll();
    expect(r.host.failed.mock.calls.map((c) => c[0]), "点名那一条用它的整行标题").toEqual([copyText("tabBar.hide.failed", { title: "b" })]);
  });

  it("★ 宿主只收回包：界面不数结局（tab-hide.ts 里没有 EndRow · batchHead）", () => {
    const code = stripComments(readFileSync(resolve(REPO_ROOT, "src/frontend/ui/features/sessions/tab-hide.ts"), "utf8"), "ts");
    expect(code).not.toContain("EndRow");
    expect(code).not.toContain("batchHead");
  });

  it("★ 推帧说隐藏了 ⇒ 换上、照最近一份 `bar` 归组（界面不摘固定：后端做）；推帧说不隐藏了 ⇒ 换回，挪到哪儿等组的账（界面不挪先后）", async () => {
    const r = rig([tab("a"), tab("b", { pinned: true }), tab("c")]);
    r.h.hide(["b"]);
    await flushAll();
    expect(r.h.land("b", SELF)).toBe(true);
    const b = r.store.tabs.get("b")!;
    expect([b.hidden, b.pinned]).toEqual([SELF, true]);
    expect(r.prefs.stamp).toHaveBeenCalledWith(b);
    expect(r.h.land("b", SELF), "同一格再来一次 ⇒ 不动").toBe(false);
    r.store.orderedIds = ["a", "c", "b"];
    r.said[0].undo!.run();
    expect(r.h.land("b", null)).toBe(true);
    expect(b.hidden).toBeNull();
    expect(r.store.orderedIds, "先后住后端：界面不挪").toEqual(["a", "c", "b"]);
  });

  it("取消隐藏：规则隐藏的也交出隐藏组；推帧到了只换那一格、不挪先后", () => {
    const r = rig([tab("a", { hidden: BG }), tab("b"), tab("c")]);
    r.h.unhide(["a", "b"]);
    expect(r.host.send.mock.calls).toEqual([[OUT_OF_HIDDEN, [item("a")]]]);
    r.h.land("a", null);
    expect(r.store.orderedIds).toEqual(["a", "b", "c"]);
  });

  it("★ 组的账还没到（不知道隐藏组）⇒ 隐藏 · 取消隐藏都不交", async () => {
    const r = rig([tab("a"), tab("b", { hidden: SELF })]);
    r.prefs.hiddenGroup.mockReturnValue(null);
    r.h.hide(["a"]);
    r.h.unhide(["b"]);
    await flushAll();
    expect(r.host.send).not.toHaveBeenCalled();
  });

  it("★ 进 · 出隐藏交的是 `sessions-batch move`、组记录是组的账里那一份；界面不写隐藏组的 id，也没有单条那一格的三态", () => {
    expect(INTO_HIDDEN).toEqual({ move: { join: REC, leave: null } });
    expect(OUT_OF_HIDDEN).toEqual({ move: { join: null, leave: HID } });
    for (const f of ["session-hidden.ts", "session-hidden-cmds.ts", "tab-hide.ts", "tab-bar-prefs.ts", "tab-bar-view.ts", "tab-store.ts", "history/views/history.ts"]) {
      const code = stripComments(readFileSync(resolve(REPO_ROOT, "src/frontend/ui/features/sessions", f), "utf8"), "ts");
      expect(code, f).not.toMatch(/undoHide|HideAsk|"rule"|clear_hide|hide: |(id|leave|gid|join)\s*[:=]+\s*"hidden"|reap\(|hiddenOpen/);
    }
  });
});

describe("菜单：右键两项 · 批量两项", () => {
  const menuHost = (t: Tab): TabMenuHost & { hide: ReturnType<typeof vi.fn>; unhide: ReturnType<typeof vi.fn> } =>
    ({
      tab: () => t,
      isAttachable: () => true,
      collectionsLoaded: () => true,
      collections: () => [],
      groupAt: () => null,
      joinGroup: vi.fn(),
      foundGroup: vi.fn(),
      leaveGroup: vi.fn(),
      pinnedLoaded: () => true,
      togglePin: vi.fn(),
      close: vi.fn(),
      hide: vi.fn(),
      unhide: vi.fn(),
      openCwd: vi.fn(),
      terminal: vi.fn(),
    }) as never;
  const labels = (): string[] => [...document.body.querySelectorAll("[role^=menuitem] [data-part=label]")].map((x) => x.textContent ?? "");
  const press = (label: string): void => {
    const b = [...document.body.querySelectorAll<HTMLElement>("[role^=menuitem]")].find((x) => x.querySelector("[data-part=label]")?.textContent === label);
    expect(b, `菜单里没有「${label}」：${labels().join(" | ")}`).toBeDefined();
    b!.click();
  };

  it("★ 活的标签页：有「隐藏」、点了交宿主；「已隐藏」里的：只有「取消隐藏」，不固定、不分组", () => {
    const t = tab("a");
    const h = menuHost(t);
    new TabMenu(h, {} as TabSessionActions).open(new MouseEvent("contextmenu"), "a");
    expect(labels()).toContain(copyText("tabMenu.pin.pin"));
    press(copyText("history.menu.hide"));
    expect(h.hide).toHaveBeenCalledWith(["a"]);
    document.body.innerHTML = "";
    const u = tab("u", { hidden: BG });
    const hu = menuHost(u);
    new TabMenu(hu, {} as TabSessionActions).open(new MouseEvent("contextmenu"), "u");
    expect(labels()).not.toContain(copyText("history.menu.hide"));
    expect(labels()).not.toContain(copyText("tabMenu.pin.pin"));
    expect(labels()).not.toContain(copyText("tabMenu.collection.add"));
    press(copyText("history.menu.unhide"));
    expect(hu.unhide).toHaveBeenCalledWith(["u"]);
  });

  it("批量：「隐藏（n）」「取消隐藏（n）」各数各的，交宿主", async () => {
    const tabs = [tab("a"), tab("b"), tab("c", { hidden: SELF })];
    const host = { tab: (s: string) => tabs.find((t) => t.sessionId === s), collectionsLoaded: () => true, collections: () => [], pinnedLoaded: () => true, landPinned: vi.fn(), joinGroup: vi.fn(), foundGroup: vi.fn(), leaveGroup: vi.fn(), closeTabs: vi.fn(), hide: vi.fn(), unhide: vi.fn() } satisfies TabBatchHost;
    openBatchMenu(new MouseEvent("contextmenu"), ["a", "b", "c"], host, { stop: vi.fn(), start: vi.fn(), confirm: vi.fn() } as never);
    expect(labels()).toEqual(expect.arrayContaining([copyText("tabBatch.menu.hide", { n: 2 }), copyText("tabBatch.menu.unhide", { n: 1 })]));
    expect(labels(), "隐藏组里的不算进固定（同单个右键）").toContain(copyText("tabBatch.menu.pin", { n: 2 }));
    press(copyText("tabBatch.menu.hide", { n: 2 }));
    await new Promise((r) => setTimeout(r, 0));
    expect(host.hide).toHaveBeenCalledWith(["a", "b"]);
  });

  it("组的账还没到 ⇒ 右键没有「隐藏」（还不知道隐藏组）", () => {
    const t = tab("a");
    new TabMenu({ ...menuHost(t), collectionsLoaded: () => false }, {} as TabSessionActions).open(new MouseEvent("contextmenu"), "a");
    expect(labels()).not.toContain(copyText("history.menu.hide"));
  });

  // 一整条：右键「隐藏」→ 交本机后端 → 那台推「会话隐藏」那一帧 → 画进隐藏组。本机会话与远端会话各一次（交的那一项带会话那台）。
  for (const origin of [LOCAL, "dev"]) {
    it(`★ 右键「隐藏」⇒ 推帧一到、组的账重读那一份就出现在隐藏组里（${origin === LOCAL ? "本机" : "远端"}会话）`, async () => {
      const r = await bar([tab("a"), tab("b", { origin })]);
      const sent: unknown[] = [];
      const hider: TabHide = new TabHide(r.store, r.prefs, {
        send: async (op, items) => {
          sent.push([op, items]);
          // 那台写了注解、重判，推一帧 `changed {session_hidden}`（经壳到 `setHidden`）；回包随后到。
          for (const [sid, h] of hiddenPushed({ cells: items.map((i) => ({ key: i.sid, rev: null, body: { hidden: SELF } })), all: false })) hider.land(sid, h);
          return { results: items.map((i) => ({ machine: i.machine, sid: i.sid, outcome: "done", why: null, said: null, copyDetail: "", title: i.sid, session: null })), said: "S", failed: false, lines: [], copyDetail: "", windows: [], undo: [] };
        },
        say: vi.fn(),
        failed: vi.fn(),
        refreshTabBar: () => r.view.refresh(),
      });
      new TabMenu({ ...menuHost(r.store.tabs.get("b")!), hide: (s: readonly string[]) => hider.hide(s) }, {} as TabSessionActions).open(new MouseEvent("contextmenu"), "b");
      press(copyText("history.menu.hide"));
      await new Promise((x) => setTimeout(x, 0));
      await r.reread();
      expect(sent).toEqual([[{ move: { join: REC, leave: null } }, [{ machine: origin, sid: "b" }]]]);
      expect(rowSids(r, true)).toEqual(["b"]);
      expect(rowSids(r, false)).toEqual(["a"]);
    });
  }
});

describe("会话头：「由 X 启动」「子会话 N」读会话事实那两格与后端写好的那两句", () => {
  const facts = (extra: Record<string, unknown>): SessionFacts =>
    ({ forkedFrom: null, touchedFiles: [], usage: null, projectDir: null, agent: null, writers: [], needs: null, pending: [], lastSay: null, background: null, retries: [], startedBy: null, children: [], startedByText: null, childrenText: null, ...extra }) as unknown as SessionFacts;

  it("★ 会话事实带的 `startedBy` · `children` 与那两句落到 tab 上；没带 ⇒ 没有；变了才报变", () => {
    const t = tab("a");
    const kin = { startedBy: { sid: "p", title: "主·名", face: LIVE_FACE, hidden: null }, children: [{ sid: "k1", title: "子·一", live: true, hidden: { by: "child" as const, said: "s" } }, { sid: "k2", title: "子·二", live: false, hidden: null }], startedByText: "BY-LINE", childrenText: "KIDS-LINE" };
    const ch = applyFacts(t, facts(kin));
    expect(ch.lineage).toBe(true);
    expect(t.lineage).toEqual(kin);
    expect(applyFacts(t, facts(structuredClone(kin))).lineage).toBe(false);
    expect(applyFacts(t, facts({ ...structuredClone(kin), childrenText: "KIDS-2" })).lineage, "那一句变了也报变").toBe(true);
    applyFacts(t, facts({}));
    expect(t.lineage).toEqual(NO_LINEAGE);
    expect(lineageOf({ startedBy: null, children: [], startedByText: null, childrenText: null })).toBe(NO_LINEAGE);
  });

  it("★ 会话头：已隐藏标（悬停是那一句）· 由 X 启动（照后端那一句，点了切回主会话）· 子会话 N（照后端那一句，点开列子会话、点一行切过去）", () => {
    const parent = tab("p");
    const kid = tab("k1");
    const t = tab("a", { hidden: SELF, lineage: { startedBy: { sid: "p", title: "主·名", face: LIVE_FACE, hidden: null }, children: [{ sid: "k1", title: "子·一", face: LIVE_FACE, hidden: BG }, { sid: "gone", title: "子·二", face: ENDED_FACE, hidden: null }], startedByText: "BY-LINE", childrenText: "KIDS-LINE" } });
    const host = { active: () => t, openCwd: vi.fn(), front: vi.fn(), view: vi.fn(), find: vi.fn(), more: vi.fn(), resume: vi.fn(), reconnect: vi.fn(), planMark: () => null, menuItem: () => null, displayItems: () => [], tabOf: (sid: string) => (sid === "p" ? parent : sid === "k1" ? kid : null), switchTo: vi.fn(), switching: NO_SWITCHING };
    const h = new SessionHead(host);
    document.body.appendChild(h.el);
    h.render(NOW);
    expect(h.el.querySelector("[data-head=hidden]")?.textContent).toBe(copyText("history.row.hidden"));
    const p = h.el.querySelector<HTMLButtonElement>("[data-head=parent]")!;
    expect(p.textContent).toBe("BY-LINE");
    p.click();
    expect(host.switchTo).toHaveBeenCalledWith("p");
    const c = h.el.querySelector<HTMLButtonElement>("[data-head=children]")!;
    expect(c.textContent).toBe("KIDS-LINE");
    c.click();
    const rows = [...document.body.querySelectorAll<HTMLElement>("[role^=menuitem]")];
    expect(rows.map((x) => x.querySelector("[data-part=label]")?.textContent)).toEqual(["子·一", "子·二"]);
    rows[0].click();
    expect(host.switchTo).toHaveBeenLastCalledWith("k1");
  });

  it("没有血缘、不隐藏 ⇒ 一颗都不出", () => {
    const t = tab("a");
    const h = new SessionHead({ active: () => t, openCwd: vi.fn(), front: vi.fn(), view: vi.fn(), find: vi.fn(), more: vi.fn(), resume: vi.fn(), planMark: () => null, menuItem: () => null, displayItems: () => [], tabOf: () => null, switchTo: vi.fn(), switching: NO_SWITCHING });
    h.render(NOW);
    expect(h.el.querySelectorAll("[data-head=hidden], [data-head=parent], [data-head=children]").length).toBe(0);
  });
});

describe("设置：行为页那个开关不在了 · 机器页两行", () => {
  it("★ 「显示分身会话」整条删了：行为里没有那一格、配置键不登记、文案表里没有那三条", () => {
    expect("showBgSessions" in behaviorIn({ showBgSessions: false })).toBe(false);
    expect(Object.keys(CONFIG_KEY_OWNERS)).not.toContain("showBgSessions");
    const keys = Object.keys(copyTableEntries());
    for (const k of ["settingsPanel.behavior.showHiddenTasks", "settingsPanel.behavior.showHiddenTasksHelp", "settingsPanel.behavior.hiddenTasks"]) expect(keys).not.toContain(k);
  });

  it("★ 机器页：子会话 · 分身会话两行，读回之前灰着、哪一段都不选（缺省只住后端）；照那台读回的实际值画；点了交 `prefs-set {childTab | bgTab}`", async () => {
    let answer: (v: unknown) => void = () => {};
    vi.mocked(readPrefs).mockReturnValue(new Promise((r) => (answer = r)) as never);
    vi.mocked(setPrefs).mockResolvedValue({ state: "ok", prefs: { launchers: {}, resumeWhere: "managed", models: {}, permissionModes: {}, contextLimits: {}, agentHomes: {}, childTab: "show", bgTab: "hide" } } as never);
    const m = machineLaunchRows(LOCAL, "m-1");
    document.body.append(...m.rows);
    m.load();
    await new Promise((r) => setTimeout(r, 0));
    const seg = (role: string): HTMLElement => document.body.querySelector<HTMLElement>(`[data-role=${role}]`)!;
    const on = (role: string): string | undefined => seg(role).querySelector<HTMLElement>("[aria-checked=true]")?.dataset.key;
    const grey = (role: string): string | null => seg(role).querySelector("[role=radiogroup]")!.getAttribute("aria-disabled");
    expect([on("child-tab"), on("bg-tab")], "读回之前不画缺省").toEqual([undefined, undefined]);
    expect([grey("child-tab"), grey("bg-tab")]).toEqual(["true", "true"]);
    seg("bg-tab").querySelector<HTMLElement>("[data-key=hide]")!.click();
    expect(vi.mocked(setPrefs), "读回之前点了不交").not.toHaveBeenCalled();
    // 那台读回的不是缺省那一组（子会话显示 · 分身隐藏）⇒ 照它画。
    answer({ state: "ok", reason: null, detail: null, path: null, prefs: { launchers: {}, resumeWhere: "managed", models: {}, permissionModes: {}, contextLimits: {}, agentHomes: {}, childTab: "show", bgTab: "hide" } });
    await new Promise((r) => setTimeout(r, 0));
    expect([on("child-tab"), on("bg-tab")]).toEqual(["show", "hide"]);
    expect([grey("child-tab"), grey("bg-tab")]).toEqual(["false", "false"]);
    seg("child-tab").querySelector<HTMLElement>("[data-key=hide]")!.click();
    await new Promise((r) => setTimeout(r, 0));
    expect(vi.mocked(setPrefs)).toHaveBeenCalledWith(LOCAL, { childTab: "hide" });
    expect(on("child-tab"), "画写完读回的那一份").toBe("show");
    expect(seg("child-tab").textContent).toContain(copyText("settings.machine.childTab"));
  });
});
