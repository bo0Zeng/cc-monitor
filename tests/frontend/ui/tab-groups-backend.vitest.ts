// 标签页的判据（vitest + jsdom，真 TabManager）：组是后端的数据：栏照账画 · 写到会话那台 · 点 × 出组。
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

import { invoke } from "@tauri-apps/api/core";
import { withHistoryReads } from "../../test-support/chan-fake";
import { failToast, undoToast } from "../../../src/frontend/ui/kit/toast";
import { TabManager } from "../../../src/frontend/ui/features/sessions/tabs";
import type { TabGroup } from "../../../src/frontend/ui/features/sessions/tab-bar-prefs";
import { goldenFace } from "../../test-support/session-faces";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { copyText } from "../../../src/frontend/ui/copy-table";
import type { Edit } from "./config-patch-fake";
import { before, END, home, groupMenuItem, membersOf, groupBackend, settleGroups, makeTM, dropTabs } from "./tabs-rig";


// ==========================================================================
// 组是后端的数据：组跟着组员走（每台只存自己有组员的那一片）、组员与固定是会话注解（住会话那台）；会话自己结束后仍算组员；人点 × 就从栏上关掉（交组的账 `dismiss`）。
// 这台 config.json 不存组 · 组员在两台 · 点 × 交 dismiss（会话自己结束不算）· 谁都不剩栏里那一组才没 · 重启照账带组。真 TabManager ＋ 组的后端替身。
// ==========================================================================
describe("组是后端的数据：栏照账画 · 写到会话那台 · 点 × 交 dismiss", () => {
  let tm: TabManager;
  let be: ReturnType<typeof groupBackend>;
  let disk: Record<string, unknown>;
  /** 交给这台 `config.json` 的补丁。 */
  let sent: Edit[];
  const colsOf = (): TabGroup[] => home(tm).prefs.collections;
  const add = (...sids: string[]): void => {
    for (const sid of sids) tm.ensureTab(sid, `/w/${sid}`, "p", LOCAL);
  };
  const close = async (sid: string): Promise<void> => {
    tm.onFace(sid, goldenFace("ended")); // × 只关已结束的
    vi.useFakeTimers();
    try {
      tm.closeTab(sid);
      await vi.advanceTimersByTimeAsync(10_000);
    } finally {
      vi.useRealTimers();
    }
    await settleGroups();
  };
  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    disk = {};
    sent = [];
    vi.mocked(invoke).mockImplementation(withHistoryReads((cmd: string, args?: unknown) => {
      if (cmd === "load_config") return Promise.resolve(JSON.parse(JSON.stringify(disk)));
      // 写只交补丁；替身只记下来（落盘语义归 Rust 写口）。
      if (cmd === "patch_config") sent.push(...(args as { edits: Edit[] }).edits);
      return Promise.resolve(undefined);
    }));
    tm = makeTM();
    be = groupBackend();
  });

  it("K1 · 走遍写组的入口：这台 `config.json` 只写收着的组那一格，每一下都交本机组的账（拖动 · 进出组交 `bar_move`，改名 · 解散交组 id）", async () => {
    await be.connect(tm);
    await tm.loadCollections();
    add("a", "b", "c", "d");
    dropTabs(tm, "a", { is: "onto", item: { machine: LOCAL, sid: "b" } }); // 拖放现建
    await settleGroups();
    const g = home(tm).store.tabs.get("a")!.group!;
    expect(g, "后端起的新组").toBe("g1");
    dropTabs(tm, "c", before("a")); // 拖放进组
    await settleGroups();
    expect(be.note(LOCAL, "c").groups).toEqual(["g1"]);
    dropTabs(tm, "c", END); // 拖出
    await settleGroups();
    expect(be.note(LOCAL, "c").groups).toEqual([]);
    home(tm).dragger.joinNow(["d"], g);
    void home(tm).prefs.renameGroup(g, "改");
    void home(tm).prefs.setCollapsed([g], true);
    await settleGroups();
    expect(be.note(LOCAL, "d").groups).toEqual(["g1"]);
    expect(be.calls).toContainEqual([LOCAL, "groups-write", { op: "bar_move", what: { is: "tabs", items: [{ machine: LOCAL, sid: "d" }] }, to: { is: "into", group: "g1" } }]);
    expect(be.calls).toContainEqual([LOCAL, "groups-write", { op: "rename", id: "g1", name: "改" }]);
    expect([...new Set(sent.map((e) => e.path.join(".")))].sort(), "只写 tab 栏那一段里这扇窗的看法（收着的组）").toEqual(["tabBar.collapsed"]);
    expect(be.calls.filter((c) => c[1] === "sessions-batch"), "拖动 · 进出组不再自己逐条交进出组").toEqual([]);
    void home(tm).prefs.dissolveGroup(g);
    await settleGroups();
    expect(be.calls).toContainEqual([LOCAL, "groups-write", { op: "dissolve", id: "g1" }]);
    expect(["a", "b", "d"].map((s) => be.note(LOCAL, s).groups), "解散 ⇒ 各组员那台摘掉那一组").toEqual([[], [], []]);
  });

  it("K1b · 组员在两台：拖放建组只交一问 `bar_move`（带各条那台）；改名 · 解散只交本机组 id；撤销解散照回包放回、同一个 id", async () => {
    await be.connect(tm);
    await tm.loadCollections();
    tm.ensureTab("a", "/c1", "p", LOCAL);
    tm.ensureTab("b", "/c2", "p", "devbox");
    dropTabs(tm, "a", { is: "onto", item: { machine: "devbox", sid: "b" } });
    await settleGroups();
    expect(be.calls).toContainEqual([LOCAL, "groups-write", { op: "bar_move", what: { is: "tabs", items: [{ machine: LOCAL, sid: "a" }] }, to: { is: "onto", item: { machine: "devbox", sid: "b" } } }]);
    expect([be.note(LOCAL, "a").groups, be.note("devbox", "b").groups]).toEqual([["g1"], ["g1"]]);
    void home(tm).prefs.renameGroup("g1", "两台");
    await settleGroups();
    expect(be.calls).toContainEqual([LOCAL, "groups-write", { op: "rename", id: "g1", name: "两台" }]);
    vi.mocked(undoToast).mockClear();
    const landed = home(tm).prefs.dissolveGroup("g1");
    home(tm).prefs.offerDissolveUndo("解散了", landed);
    await settleGroups();
    expect(be.calls).toContainEqual([LOCAL, "groups-write", { op: "dissolve", id: "g1" }]);
    expect([be.note(LOCAL, "a").groups, be.note("devbox", "b").groups], "两台都摘掉了").toEqual([[], []]);
    const undoBatches = (): number => be.calls.filter((c) => c[1] === "sessions-batch").length;
    const was = undoBatches();
    expect(vi.mocked(undoToast).mock.calls.map((c) => c[0])).toEqual(["解散了"]);
    vi.mocked(undoToast).mock.calls[0][1]();
    await settleGroups();
    expect(undoBatches() - was, "撤销交回本机一问 sessions-batch（后端给的那几问原样）").toBe(1);
    expect([be.note(LOCAL, "a").groups, be.note("devbox", "b").groups], "放回同一个 id").toEqual([["g1"], ["g1"]]);
    expect(be.calls.some((c) => c[0] === "devbox"), "全都只问本机，不直接问别的台").toBe(false);
  });

  it("★ 拖放 · 进出组：交出去不出［撤销］（再拖一次就是撤），那台拒了只有没成那一句；解散：那台回包成了才出［撤销］，拒了没有那一条（A2-17-7-3）", async () => {
    await be.connect(tm);
    await tm.loadCollections();
    for (const s of ["a", "b", "c"]) tm.ensureTab(s, `/w/${s}`, "p", LOCAL);
    dropTabs(tm, "a", { is: "onto", item: { machine: LOCAL, sid: "b" } });
    await settleGroups();
    const g = home(tm).store.tabs.get("a")!.group!;
    const name = home(tm).prefs.collections.find((c) => c.id === g)!.name;
    const offered = (): string[] => vi.mocked(undoToast).mock.calls.map((c) => c[0]);
    const failedSaid = (): number => vi.mocked(failToast).mock.calls.filter((c) => c[0] === copyText("tabBar.persist.collectionsFailed")).length;
    const closeMenus = (): void => document.body.querySelectorAll("[role=menu]").forEach((n) => n.remove());
    const dissolve = (): void => {
      (tm as unknown as { refreshTabBar: () => void }).refreshTabBar();
      (document.body.querySelector(".tab-group-more") as HTMLButtonElement).click();
      groupMenuItem(copyText("tabMenu.group.dissolve")).click();
      closeMenus();
    };
    const steps: Array<[string, () => void, string | null]> = [
      ["拖放进组", () => dropTabs(tm, "c", before("a")), null],
      ["右键进组", () => home(tm).dragger.joinNow(["c"], g), null],
      ["出组", () => home(tm).dragger.leaveNow(["a"]), null],
      ["解散", dissolve, copyText("tabBar.group.dissolved", { name })],
    ];
    for (const [what, run, title] of steps) {
      vi.mocked(undoToast).mockClear();
      vi.mocked(failToast).mockClear();
      be.refuse.group = true;
      run();
      await settleGroups();
      expect(offered(), `${what}：那台拒了 ⇒ 没有［撤销］那一条`).toEqual([]);
      expect(failedSaid(), `${what}：只有没成那一句`).toBeGreaterThan(0);
      be.refuse.group = false;
      run();
      expect(offered(), `${what}：回包之前不出［撤销］`).toEqual([]);
      await settleGroups();
      expect(offered(), `${what}：那台收下了`).toEqual(title === null ? [] : [title]);
      if (title !== null) {
        vi.mocked(undoToast).mock.calls[0][1]();
        await settleGroups();
      }
    }
  });

  // 点 × ＝ 从栏上关掉：交组的账 `dismiss`（那台记关掉那一刻 · 取消固定 · 摘 rank），组员关系不动；会话自己结束（进程退出）不算关掉。
  it("K2 · 点 × 关掉组里的 tab ⇒ 交 `dismiss`、不出组；栏上那一组里谁都不剩 ⇒ 组头不画、不另发解散；会话只是结束了 ⇒ 照旧在栏上", async () => {
    be.group("g", "白天");
    be.note(LOCAL, "a").groups = ["g"];
    be.note(LOCAL, "b").groups = ["g"];
    add("a", "b");
    await be.connect(tm);
    expect(membersOf(tm, "g")).toEqual(["a", "b"]);
    tm.onFace("b", goldenFace("ended")); // b 自己结束了：不是人点 ×
    await settleGroups();
    expect(membersOf(tm, "g"), "会话结束 ≠ 关掉").toEqual(["a", "b"]);
    await close("a");
    expect(be.calls).toContainEqual([LOCAL, "groups-write", { op: "dismiss", items: [{ machine: LOCAL, sid: "a" }] }]);
    expect(be.note(LOCAL, "a").groups, "关掉不出组").toEqual(["g"]);
    expect(membersOf(tm, "g"), "还有 b ⇒ 组在").toEqual(["b"]);
    await close("b");
    expect(home(tm).bar.groupParts("g"), "栏上那一组谁都不剩 ⇒ 组头不画").toBeUndefined();
    expect(be.calls.some((c) => (c[2] as { op?: string }).op === "dissolve"), "关掉从不另发解散").toBe(false);
    expect(be.calls.filter((c) => c[1] === "sessions-batch" || c[1] === "history-annotate"), "不再逐条出组 · 取消固定").toEqual([]);
  });

  it("K3 · 拖出 / 右键移出：组里谁都不剩（账上的）⇒ 栏里那一组没了；还有不在栏里的组员 ⇒ 组在", async () => {
    be.group("g", "白天");
    be.group("h", "夜里");
    be.note(LOCAL, "a").groups = ["g"];
    be.note(LOCAL, "b").groups = ["g"];
    be.note(LOCAL, "c").groups = ["h"];
    be.note("devbox", "x").groups = ["h"]; // 这扇窗没开着的组员
    add("a", "b", "c");
    await be.connect(tm);
    dropTabs(tm, "a", END); // 拖出，b 还在
    await settleGroups();
    expect(colsOf().map((c) => c.id), "还有 b ⇒ g 在").toEqual(["g", "h"]);
    home(tm).dragger.leaveNow(["b"]); // 右键移出最后一个
    await settleGroups();
    expect(colsOf().map((c) => c.id), "g 谁都不剩 ⇒ 没了").toEqual(["h"]);
    home(tm).dragger.leaveNow(["c"]);
    await settleGroups();
    expect(colsOf().map((c) => c.id), "x 还在 h 里 ⇒ h 在").toEqual(["h"]);
    expect(be.calls.some((c) => (c[2] as { op?: string }).op === "dissolve"), "出组从不另发解散").toBe(false);
  });

  it("K4 · 重启后：在栏里的 tab 照 `bar` 带组；`bar` 里有、这扇窗没开着的（组员 · 固定）复活出来、也带组；`bar` 里没有的不凭空造", async () => {
    be.group("G", "甲");
    be.group("H", "乙");
    be.note(LOCAL, "a").groups = ["G"];
    be.note(LOCAL, "b").groups = ["G"];
    be.note(LOCAL, "c").groups = ["H"];
    const p = be.note(LOCAL, "p");
    p.groups = ["H"];
    p.pinned = true;
    be.note(LOCAL, "gone").dismissed = true; // 关掉过 ⇒ 不在栏上
    await be.connect(tm);
    add("a", "c");
    const carried = Object.fromEntries(
      [...home(tm).store.tabs.values()].filter((t) => t.group !== null).map((t) => [t.sessionId, t.group]),
    );
    expect(carried).toEqual({ a: "G", b: "G", c: "H", p: "H" });
    expect(home(tm).store.tabs.has("gone")).toBe(false);
    expect(home(tm).bar.visibleOrder(), "固定的置顶：乙（p 在里面）在甲前面").toEqual(["p", "c", "a", "b"]);
  });
});
