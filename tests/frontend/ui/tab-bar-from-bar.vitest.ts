// 栏照成品画的判据（vitest + jsdom，真 TabManager）：先后 · 缩进 · 画在哪一组只照 `groups-read` 回包的 `bar`；
// 拖动 · 关掉只交意图（`groups-write` 的 `bar_move` · `dismiss`），交完不改内存，等推送重读。组的账替身回包带 `bar`；另打 `tab-drop.ts` 那几样纯函数。
// 替身与夹具住 `tabs-rig-mocks.ts` · `tabs-rig.ts`（几份标签页判据共用）。

import { describe, it, expect, vi, beforeEach } from "vitest";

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

import { failToast } from "../../../src/frontend/ui/kit/toast";
import { TabManager } from "../../../src/frontend/ui/features/sessions/tabs";
import { goldenFace } from "../../test-support/session-faces";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { home, settleGroups } from "./tabs-rig";
import { owned } from "../../test-support/owned-tab-manager.ts";
import { GroupBook, type GroupCall } from "../../../src/frontend/ui/features/sessions/group-book";
import { keyGroupMoveTarget, keyLeaveTarget, keyMoveTarget, layRows, pickDrop, rowKey, type RowRect } from "../../../src/frontend/ui/features/sessions/tab-drop";
import type { BarRow } from "../../../src/frontend/ui/generated/sessions/BarRow";
import type { GroupRead } from "../../../src/frontend/ui/generated/sessions/GroupRead";
import type { GroupsRead } from "../../../src/frontend/ui/generated/sessions/GroupsRead";
import type { GroupsWriteReq } from "../../../src/frontend/ui/generated/sessions/GroupsWriteReq";
import type { GroupMissed } from "../../../src/frontend/ui/generated/sessions/GroupMissed";
import type { HereGroup } from "../../../src/frontend/ui/generated/sessions/HereGroup";


const YES = { can: "yes" } as const;
const factsOf = (sid: string) => ({ title: `标题-${sid}`, cwd: `/w/${sid}`, record: `/p/${sid}.jsonl`, account: null, bg: false, at: null });
const tabLine = (sid: string, indent: number, group?: string, pinned = false): BarRow => ({
  is: "tab",
  origin: LOCAL,
  sid,
  indent,
  ...(group !== undefined ? { group } : {}),
  pinned,
  face: goldenFace("live-working"),
  facts: factsOf(sid),
});
const groupLine = (id: string, indent: number, folded = false): BarRow => ({ is: "group", id, indent, folded });
const groupRead = (id: string, name: string, more: Partial<GroupRead> = {}): GroupRead => ({
  id,
  kind: "user",
  can: { rename: YES, dissolve: YES, nest: YES },
  name,
  title: name,
  made: 1,
  named: 1,
  known: { is: "now" },
  depth: 1,
  into: [],
  members: [],
  counts: [],
  ...more,
});

/** 组的账替身：`groups-read` 回 `state.read`；`groups-write` 记下来，`bar_move` · `dismiss` 回 `placed`（`made` · `missed` 照 `state`），交完照 `state.after` 换一份读。 */
function barBackend() {
  const calls: Array<[string, string, unknown]> = [];
  const state: { read: GroupsRead; made: HereGroup | null; missed: GroupMissed[]; after: ((r: GroupsWriteReq) => void) | null } = {
    read: { groups: [], pinned: [], machines: [], bar: [] },
    made: null,
    missed: [],
    after: null,
  };
  const call: GroupCall = async (origin, cmd, req) => {
    calls.push([origin, cmd, structuredClone(req)]);
    if (cmd === "groups-read") return structuredClone(state.read) as never;
    if (cmd === "groups-write") {
      const r = req as GroupsWriteReq;
      state.after?.(r);
      if (r.op === "bar_move" || r.op === "dismiss") return { is: "placed", missed: state.missed, ...(state.made ? { made: state.made } : {}) } as never;
      if (r.op === "make_for") return { is: "made", id: "g7", name: "b", made: 1, named: 1 } as never;
      if (r.op === "nest") return { is: "sent", id: r.id, missed: [], undo: [], regroup: [] } as never;
      throw new Error(`替身没料到 groups-write ${r.op}`);
    }
    if (cmd === "sessions-batch") return { results: [], said: "", failed: false, lines: [], copyDetail: "", windows: [], undo: [] } as never;
    return { entry: {}, prev_title: null } as never;
  };
  return { book: new GroupBook(call, 0), calls, state };
}

/** 甲（顶层）里有 b 与子组乙（c）；d 在甲前、a 在甲后。 */
const NESTED: GroupsRead = {
  groups: [groupRead("g1", "甲"), groupRead("g2", "乙", { parent: "g1", depth: 2 })],
  pinned: [],
  machines: [],
  bar: [tabLine("d", 0), groupLine("g1", 0), tabLine("b", 1, "g1"), groupLine("g2", 1), tabLine("c", 2, "g2"), tabLine("a", 0)],
};

/** 真 `TabManager`，不经 `tabs-rig.ts::makeTM` 的宣告替身（这里的标签页不要脸：活不活这几条不看）。 */
function bareTM(): TabManager {
  document.body.innerHTML = "";
  const barEl = document.createElement("div");
  const streamRootEl = document.createElement("div");
  document.body.append(barEl, streamRootEl);
  return owned(new TabManager(barEl, streamRootEl));
}

describe("栏照成品画：先后 · 缩进 · 组只照 `bar`；拖动 · 关掉只交意图", () => {
  let tm: TabManager;
  let be: ReturnType<typeof barBackend>;
  const groupName = (gid: string): string | null | undefined => home(tm).bar.groupParts(gid)?.head.querySelector(".tab-group-name")?.textContent;
  const connect = async (read: GroupsRead): Promise<void> => {
    be.state.read = structuredClone(read);
    tm.attachGroups(be.book);
    await be.book.again();
    await settleGroups();
  };
  beforeEach(() => {
    vi.clearAllMocks();
    tm = bareTM();
    be = barBackend();
    for (const sid of ["a", "b", "c", "d"]) tm.ensureTab(sid, `/w/${sid}`, "p", LOCAL);
  });

  it("★ 先后 · 缩进 · 组头名字照 `bar` 与 `groups`；替身换了 `bar` 再推一次，栏跟着换", async () => {
    await connect(NESTED);
    expect(home(tm).bar.visibleOrder()).toEqual(["d", "b", "c", "a"]);
    expect(home(tm).store.tabs.get("c")!.group, "画在哪一组照 `bar` 那一格").toBe("g2");
    expect(groupName("g1")).toBe("甲");
    expect(home(tm).bar.groupParts("g1")!.list.contains(home(tm).bar.groupParts("g2")!.wrap), "子组的块在父组的块里").toBe(true);
    be.state.read.bar = [tabLine("a", 0), tabLine("d", 0), groupLine("g1", 0), tabLine("b", 1, "g1"), groupLine("g2", 1), tabLine("c", 2, "g2")];
    be.book.poke();
    await settleGroups();
    expect(home(tm).bar.visibleOrder()).toEqual(["a", "d", "b", "c"]);
  });

  it("★ `bar` 里没有的活标签排顶层最后、隐藏组之前；收着的组里的组头与标签标 tucked；没开着的不画、组里一条不剩组头也不画", () => {
    const bar = [groupLine("g1", 0), tabLine("b", 1, "g1"), groupLine("g2", 1), tabLine("c", 2, "g2"), groupLine("g3", 0), tabLine("gone", 1, "g3"), groupLine("hid", 0, true), tabLine("x", 1, "hid")];
    const rows = layRows(bar, (sid) => sid !== "gone", [{ sid: "n", origin: LOCAL }], new Set(["g1"]), "hid");
    const said = rows.map((r) => (r.kind === "head" ? `组${r.gid}` : r.sid) + (r.tucked ? "·藏" : ""));
    expect(said).toEqual(["组g1", "b·藏", "组g2·藏", "c·藏", "n", "组hid", "x"]);
  });

  it("★ 把一个组拖进另一个组：整组压在 `into` 里那一组的组头中段、停留攒满 ⇒ `into`；没攒满不是；不在 `into` · 在自己子树上 ⇒ 没有落点", async () => {
    const rects: RowRect[] = [
      { kind: "head", gid: "g1", indent: 0, parent: null, top: 0, height: 26 },
      { kind: "tab", sid: "b", origin: LOCAL, gid: "g1", indent: 1, top: 26, height: 28 },
      { kind: "head", gid: "g3", indent: 0, parent: null, top: 60, height: 26 },
      { kind: "tab", sid: "e", origin: LOCAL, gid: "g3", indent: 1, top: 86, height: 28 },
    ];
    const g3 = { kind: "group", gid: "g3", parent: null, into: ["g1"], nest: true } as const;
    const armed = rowKey(rects[0]);
    expect(pickDrop(rects, 13, g3, armed)).toEqual({ is: "into", group: "g1" });
    expect(pickDrop(rects, 13, g3, null)).not.toEqual({ is: "into", group: "g1" });
    expect(pickDrop(rects, 13, { ...g3, into: [] }, armed), "目标不在 `into` 里").toBeNull();
    expect(pickDrop(rects, 95, g3, null), "落在自己子树上").toBeNull();
    await connect(NESTED);
    home(tm).dragger.drop({ is: "group", id: "g2" }, { is: "top" });
    await settleGroups();
    expect(be.calls).toContainEqual([LOCAL, "groups-write", { op: "bar_move", what: { is: "group", id: "g2" }, to: { is: "top" } }]);
  });

  it("★ 拖完、推送来之前 `orderedIds` 与 `Tab.group` 不动；推来的 `bar` 换了先后，栏才跟着换", async () => {
    await connect(NESTED);
    const order = [...home(tm).store.orderedIds];
    const seen = home(tm).bar.visibleOrder();
    be.state.after = (r) => {
      if (r.op === "bar_move") be.state.read.bar = [tabLine("d", 0), groupLine("g1", 0), tabLine("a", 1, "g1"), tabLine("b", 1, "g1"), groupLine("g2", 1), tabLine("c", 2, "g2")];
    };
    home(tm).dragger.drop({ is: "tabs", items: [{ machine: LOCAL, sid: "a" }] }, { is: "before", item: { machine: LOCAL, sid: "b" } });
    expect(home(tm).store.orderedIds, "不先改顺序").toEqual(order);
    expect(home(tm).store.tabs.get("a")!.group, "不先改组").toBeNull();
    expect(home(tm).bar.visibleOrder()).toEqual(seen);
    await settleGroups();
    expect(be.calls).toContainEqual([LOCAL, "groups-write", { op: "bar_move", what: { is: "tabs", items: [{ machine: LOCAL, sid: "a" }] }, to: { is: "before", item: { machine: LOCAL, sid: "b" } } }]);
    expect(home(tm).bar.visibleOrder(), "推来的那一份到了才换").toEqual(["d", "a", "b", "c"]);
    expect(home(tm).store.tabs.get("a")!.group).toBe("g1");
  });

  it("★ 键盘挪位：组里最后一条往下 ⇒ 组后面（那一层后面没有 ⇒ 组里 `into` 父组、顶层 `top`）", () => {
    const rows = layRows(NESTED.bar, () => true, [], new Set());
    expect(keyMoveTarget(rows, ["c"], 1), "乙在甲里、乙后面甲里没有别的").toEqual({ is: "into", group: "g1" });
    expect(keyMoveTarget(rows, ["b"], -1), "甲里第一条往上 ⇒ 甲前面").toEqual({ is: "after", item: { machine: LOCAL, sid: "d" } });
    const flat = layRows([tabLine("d", 0), groupLine("g1", 0), tabLine("b", 1, "g1")], () => true, [], new Set());
    expect(keyMoveTarget(flat, ["b"], 1)).toEqual({ is: "top" });
  });

  it("★ 说不出的落点 ⇒ `null`：组前 · 组后隔着同一层的别的组不越过去；隐藏组不算那一层的组；整组同一层挪位不看 `can.nest`；键盘不落在被挪的那几条自己身上", () => {
    const sib = layRows([tabLine("t", 0), groupLine("g0", 0), tabLine("x", 1, "g0"), groupLine("g1", 0), tabLine("y", 1, "g1"), groupLine("g2", 0), tabLine("z", 1, "g2")], () => true, [], new Set());
    const rects = sib.map((r, i) => ({ ...r, top: i * 30, height: 30 })) as RowRect[];
    const g2 = rects.findIndex((r) => r.kind === "head" && r.gid === "g2");
    expect(pickDrop(rects, rects[g2].top + 2, { kind: "tabs", sids: ["n"] }, null), "g2 前面隔着 g1 · g0").toBeNull();
    expect(keyGroupMoveTarget(sib, "g2", -1), "g2 往上一格是 g1 前面：再前面是组，说不出").toBeNull();
    expect(keyGroupMoveTarget(sib, "g0", -1)).toEqual({ is: "before", item: { machine: LOCAL, sid: "t" } });
    expect(keyMoveTarget(sib, ["x"], 1), "g0 后面是 g1：说不出").toBeNull();
    expect(keyMoveTarget(sib, ["z"], 1), "g2 后面同一层没有了 ⇒ 顶层末尾").toEqual({ is: "top" });
    const withHidden = layRows([groupLine("g0", 0), tabLine("x", 1, "g0"), groupLine("hid", 0, true), tabLine("h", 1, "hid")], () => true, [], new Set(), "hid");
    expect(keyMoveTarget(withHidden, ["x"], 1), "隐藏组恒在最后，不挡顶层末尾").toEqual({ is: "top" });
    const flat = [tabLine("a", 0), tabLine("b", 0), groupLine("g", 0), tabLine("c", 1, "g")];
    const fr = layRows(flat, () => true, [], new Set()).map((r, i) => ({ ...r, top: i * 30, height: 30 })) as RowRect[];
    expect(pickDrop(fr, 5, { kind: "group", gid: "g", parent: null, into: [], nest: false }, null), "同一层换位：不要 can.nest").toEqual({ is: "before", item: { machine: LOCAL, sid: "a" } });
    const two = layRows([groupLine("g", 0), tabLine("c", 1, "g"), tabLine("d", 1, "g"), tabLine("e", 0)], () => true, [], new Set());
    expect(keyLeaveTarget(two, ["c", "e"]), "组后那一条正是被挪的：不交").toBeNull();
  });

  it("★ 只一条「新建分组」：交 `make_for` 那一条（名字后端起）；原来在组里 ⇒ 进新组那一问同时出原来那一组", async () => {
    await connect(NESTED);
    home(tm).dragger.foundNow(["b"]);
    await settleGroups();
    expect(be.calls).toContainEqual([LOCAL, "groups-write", { op: "make_for", items: [{ machine: LOCAL, sid: "b" }] }]);
    expect(be.calls).toContainEqual([LOCAL, "sessions-batch", { op: { move: { join: { id: "g7", name: "b", made: 1, named: 1 }, leave: "g1" } }, items: [{ machine: LOCAL, sid: "b" }] }]);
  });

  it("★ 点 × 关掉一个已结束的、撤销期过了 ⇒ 交 `dismiss {items}`；不交 `sessions-batch move` 与 `history-annotate {pinned}`", async () => {
    const read = structuredClone(NESTED);
    read.bar = [tabLine("a", 0, undefined, true), tabLine("d", 0), groupLine("g1", 0), tabLine("b", 1, "g1"), groupLine("g2", 1), tabLine("c", 2, "g2")];
    await connect(read);
    tm.onFace("b", goldenFace("ended"));
    vi.useFakeTimers();
    try {
      tm.closeTab("b");
      await vi.advanceTimersByTimeAsync(10_000);
    } finally {
      vi.useRealTimers();
    }
    await settleGroups();
    expect(be.calls).toContainEqual([LOCAL, "groups-write", { op: "dismiss", items: [{ machine: LOCAL, sid: "b" }] }]);
    expect(be.calls.filter(([, cmd]) => cmd === "sessions-batch" || cmd === "history-annotate")).toEqual([]);
  });

  it("★ `barMove` 回 `made` ⇒ 新组那一行画出来时名字框开着；回 `missed` ⇒ 出「分组没交成」那一条", async () => {
    await connect(NESTED);
    be.state.made = { id: "g9", name: "分组 1", made: 5, named: 5 };
    be.state.after = (r) => {
      if (r.op !== "bar_move") return;
      be.state.read.groups.push(groupRead("g9", "分组 1"));
      be.state.read.bar = [groupLine("g9", 0), tabLine("d", 0, "g9"), tabLine("a", 0 + 1, "g9"), groupLine("g1", 0), tabLine("b", 1, "g1"), groupLine("g2", 1), tabLine("c", 2, "g2")];
    };
    home(tm).dragger.drop({ is: "tabs", items: [{ machine: LOCAL, sid: "a" }] }, { is: "onto", item: { machine: LOCAL, sid: "d" } });
    await settleGroups();
    expect(home(tm).bar.groupParts("g9")?.head.querySelector("input"), "名字框开着").not.toBeNull();
    be.state.made = null;
    be.state.after = null;
    be.state.missed = [{ origin: "devbox", unsure: false, why: copyText("reason.link.lost") }];
    home(tm).dragger.drop({ is: "tabs", items: [{ machine: LOCAL, sid: "b" }] }, { is: "top" });
    await settleGroups();
    expect(vi.mocked(failToast).mock.calls.map((c) => c[0])).toContain(copyText("tabBar.persist.collectionsFailed"));
  });
});
