// 标签页的判据（vitest + jsdom，真 TabManager）：标签栏的先后：已结束的留在原位 · 栏内拖动只交意图、推来那一份才重排 · bg tab 与普通 tab 同一套。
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

import { owned } from "../../test-support/owned-tab-manager.ts";
import { TabManager } from "../../../src/frontend/ui/features/sessions/tabs";
import tg from "../../../src/frontend/ui/features/sessions/tab-group.module.css";
import type { TabGroup } from "../../../src/frontend/ui/features/sessions/tab-bar-prefs";
import { announced, goldenFace } from "../../test-support/session-faces";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { before, END, home, membersOf, makeTM, groupBackend, settleGroups, dropTabs } from "./tabs-rig";


// ===== 已结束的 tab 留在原位（原先的独立归档区，抽屉已删）=====
//
// `#61` 正文自陈「状态机已经有了，缺的是那个「口」」。判据钉的是**分流**本身：
// 主栏里没有它 **且** 抽屉里有它 —— 两面都钉，否则「两边各渲一份」也能过。

describe("已结束的 tab 留在原位灰着（原「P7a-1 独立归档区」）", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
  });




  it("★ 已结束的 tab 留在主栏，一个都不许消失（连 barEl 没有父节点时也一样）", () => {
    // 🔴 **本条留着，但它买的东西变了 —— 从「边界情形」变成「正题」。**
    //
    // 旧理由：抽屉是 `barEl` 的兄弟，拿不到父节点时若仍把 tab 挪进那个**孤儿**容器，
    // 它就从文档里整个不见了。那时这是一条**边界**判据（只在拿不到父节点时有意义）。
    //
    // 今天抽屉整个删了（用户逐字「没有归档这个东西……就是灰 tab」）
    // ⇒ 「已结束的 tab 留在主栏灰着」**成了正常行为本身**，这一条于是是它的正面断言。
    // ⚠ 孤儿 `barEl` 那个布景**刻意留着**：它仍是一个真的边界情形，而且这条断言
    //   在那个布景下也该成立 —— 顺手把两件事一起买了。
    // ⚠ 「灰着但还在」这句话来自 `tabs.ts` 自己的旧头注，也是要求原话。
    document.body.innerHTML = "";
    const orphanBar = document.createElement("div"); // 刻意不 append 到 body
    const streamRootEl = document.createElement("div");
    document.body.append(streamRootEl);
    const tm2 = owned(announced(new TabManager(orphanBar, streamRootEl)));
    tm2.ensureTab("a", "/c", "p", LOCAL);
    tm2.ensureTab("b", "/c", "p", LOCAL);
    tm2.switchTo("a");
    tm2.onFace("b", goldenFace("ended"));
    (tm2 as unknown as { refreshTabBar: () => void }).refreshTabBar();
    const inBar = [...(orphanBar.querySelector(".tab-list") ?? orphanBar).children].filter((e) => e.classList.contains("tab"));
    expect(inBar, "两个都该还在主栏 —— 一个都不许被挪进孤儿容器").toHaveLength(2);
  });

});


// ===== 栏内拖动排序 =====
//
// ★ 摸底订正过措辞：tear-off 的 arm 条件是 `e.clientX > barRight + 16`，
// 而那是一条**竖栏** ⇒ 空闲的不是「横向」，是 **`clientY` 从没被用过**。
// 重排走纵向，与撕离天然不争同一根轴。

describe("P7a-2 栏内拖动排序（真拖拽）", () => {
  let tm: TabManager;
  let bar: HTMLElement;
  let be: ReturnType<typeof groupBackend>;
  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    tm = makeTM();
    be = groupBackend();
    bar = document.body.firstElementChild as HTMLElement;
  });
  const flushBar = (): void =>
    (tm as unknown as { refreshTabBar: () => void }).refreshTabBar();
  /** 栏上看到的先后（照组的账那一份 `bar`）。 */
  const order = (): string[] => home(tm).bar.visibleOrder();
  const tabEls = (): HTMLElement[] => [...(bar.querySelector(".tab-list") ?? bar).children].filter((e) => e.classList.contains("tab")) as HTMLElement[];
  /** jsdom 的 getBoundingClientRect 恒零 ⇒ 按主栏里的顺序给每个 tab 造一条 40px 的带。 */
  const stubRects = (): void => {
    tabEls().forEach((el, i) => {
      el.getBoundingClientRect = () =>
        ({ top: i * 40, height: 40, bottom: i * 40 + 40, left: 0, right: 100 }) as DOMRect;
    });
  };
  const open = async (...sids: string[]): Promise<void> => {
    sids.forEach((sid, i) => tm.ensureTab(sid, `/c${i + 1}`, "p", LOCAL));
    await be.connect(tm);
    flushBar();
    stubRects();
  };
  const dragTo = (sid: string, clientY: number, clientX = 10): void => {
    // 主栏里的 DOM 顺序 == 栏上看到的先后 ⇒ 按下标取，别按文本猜。
    const root = tabEls()[order().indexOf(sid)];
    expect(root, `主栏里找不到 ${sid}`).toBeTruthy();
    root.dispatchEvent(new MouseEvent("mousedown", { button: 0, clientX: 10, clientY: 0, bubbles: true }));
    document.dispatchEvent(new MouseEvent("mousemove", { buttons: 1, clientX, clientY, bubbles: true }));
    document.dispatchEvent(new MouseEvent("mouseup", { clientX, clientY, bubbles: true }));
  };

  it("★ P7a2-Y1：纵向拖动 ⇒ 交组的账一句 `bar_move`，推来那一份到了栏才重排（落位逐项对得上）", async () => {
    await open("a", "b", "c");
    expect(order()).toEqual(["a", "b", "c"]);
    // 拖第三个（c）到最上面：clientY=10 落在第一条（0..40）的上半 ⇒ 插到 a 之前。
    dragTo("c", 10);
    expect(order(), "交完不先挪").toEqual(["a", "b", "c"]);
    await settleGroups();
    expect(be.calls).toContainEqual([LOCAL, "groups-write", { op: "bar_move", what: { is: "tabs", items: [{ machine: LOCAL, sid: "c" }] }, to: before("a") }]);
    expect(order()).toEqual(["c", "a", "b"]);
  });

  it("★ P7a2-D：拖动时**落点看得见**（插入线），撕离那一路不指示，拖完必须清掉", async () => {
    await open("a", "b", "c");
    const line = (): HTMLElement | null => document.body.querySelector<HTMLElement>(`.${tg.dropLine}`);
    const shown = (): boolean => line() !== null && !line()!.hidden;
    tabEls()[2].dispatchEvent(new MouseEvent("mousedown", { button: 0, clientX: 10, clientY: 0, bubbles: true }));
    document.dispatchEvent(new MouseEvent("mousemove", { buttons: 1, clientX: 10, clientY: 5, bubbles: true }));
    // 落点 = 第一条（a）之前：线画在 a 的上沿。
    expect(shown()).toBe(true);
    expect(line()!.style.top).toBe("-1px");
    // 拖出右缘 ⇒ armed，那一路根本不重排 ⇒ 不许再指一条不会发生的落点。
    document.dispatchEvent(new MouseEvent("mousemove", { buttons: 1, clientX: 9999, clientY: 5, bubbles: true }));
    expect(shown(), "撕离那一路不指示落点").toBe(false);
    // 先拖回非 armed 让线重新出来，否则松手时本来就没线，「拖完清干净」那句恒真。
    document.dispatchEvent(new MouseEvent("mousemove", { buttons: 1, clientX: 10, clientY: 5, bubbles: true }));
    expect(shown(), "拖回栏内应重新指示").toBe(true);
    document.dispatchEvent(new MouseEvent("mouseup", { clientX: 10, clientY: 5, bubbles: true }));
    expect(line(), "拖完必须清干净，线不许挂在那儿").toBeNull();
  });

  it("★ P7a2-Y2：armed（拖出右缘）时什么都不交、顺序一个字不动", async () => {
    await open("a", "b");
    const was = [...order()];
    tabEls()[0].dispatchEvent(new MouseEvent("mousedown", { button: 0, clientX: 10, clientY: 0, bubbles: true }));
    document.dispatchEvent(new MouseEvent("mousemove", { buttons: 1, clientX: 9999, clientY: 100, bubbles: true }));
    document.dispatchEvent(new MouseEvent("mouseup", { clientX: 9999, clientY: 100, bubbles: true }));
    await settleGroups();
    expect(order(), "撕窗口那一路不许顺带重排").toEqual(was);
    expect(be.calls.some((c) => (c[2] as { op?: string }).op === "bar_move"), "不交拖动").toBe(false);
  });

  /**
   * ★ 6d：**拖到一半，tab 不许自己跳位置。**
   *
   * 拖拽进行中组的账推来一份新的 `bar`（别处把新到的 d 排在 a 与 b 之间）⇒ 松手之前 `#tab-bar` 子节点顺序一次都不变；
   * 松手后那一次重画必须补上（守卫是推迟不是丢弃）。
   * 反空真前置：拖拽中**模型已经变了**（栏上看到的先后里 d 在第二位），而 DOM 一次都没动。
   */
  it("★ 6d：拖拽进行中推来一份把新 tab 排在中间的 `bar` ⇒ mouseup 之前 #tab-bar 子节点顺序一次都不变", async () => {
    await open("a", "b", "c");
    const barSnap = (): string =>
      [...(bar.querySelector(".tab-list") ?? bar).children].map((e) => `${e.className}#${e.textContent ?? ""}`).join(" | ");
    // 拖最后那个（c），指针停在第一条（a，0..40）的上半 ⇒ 落点 = a 之前。
    tabEls()[2].dispatchEvent(new MouseEvent("mousedown", { button: 0, clientX: 10, clientY: 0, bubbles: true }));
    document.dispatchEvent(new MouseEvent("mousemove", { buttons: 1, clientX: 10, clientY: 10, bubbles: true }));
    const during = barSnap();
    expect(during, "前置：三个 tab 都还在主栏里").toContain("tab ");
    // ⬇ 拖拽进行中：新会话 d 宣告到了，组的账把它排在 a 与 b 之间、推来一份。
    tm.ensureTab("d", "/c4", "p", LOCAL);
    be.arrange(["a", "d", "b", "c"]);
    be.book.poke();
    await settleGroups();
    expect(order(), "反空真前置：模型真的从中间插进去了（拿掉守卫时 DOM 会跟着动）").toEqual(["a", "d", "b", "c"]);
    expect(barSnap(), "拖拽中 tab 不许自己跳位置：松手前 #tab-bar 的子节点顺序一次都不许变").toBe(during);
    // ⬇ 松手之后**必须补上**那一次重画 —— 守卫不是「把刷新永久吞掉」。
    document.dispatchEvent(new MouseEvent("mouseup", { clientX: 10, clientY: 10, bubbles: true }));
    expect(barSnap(), "松手后 d 那一格要落实，否则守卫就成了静默丢刷新").not.toBe(during);
    await settleGroups();
    expect(order(), "拖动本身照常交出去、推回来（c 到 a 之前），d 留在它那一格").toEqual(["c", "a", "d", "b"]);
    expect(tabEls().length, "四个 tab 都在主栏里").toBe(4);
  });

  /**
   * ★ 6d 下半：撕窗口那一路（`armed`）不交拖动、不刷栏，松手后唯一的刷新只能来自 `teardownDrag` 补的那一次。补丢了 ⇒ 拖拽中到的 d 永远不出现在栏里。
   */
  it("★ 6d 下半：拖出右缘撕窗口 ⇒ 拖拽中被挡下的那次重画在松手时补上（d 出现在它那一格）", async () => {
    // 栏上那两个字母照会话事实里的项目名（后端切好的）：这里直接落上。
    await open("a", "b", "c");
    const named = (sid: string, dir: string): void => {
      tm.ensureTab(sid, dir, "p", LOCAL);
      home(tm).store.tabs.get(sid)!.projectName = dir.slice(1);
    };
    for (const [sid, dir] of [["a", "/c1"], ["b", "/c2"], ["c", "/c3"]]) named(sid, dir);
    flushBar();
    stubRects();
    const barTabText = (): string[] => tabEls().map((e) => e.textContent ?? "");
    tabEls()[2].dispatchEvent(new MouseEvent("mousedown", { button: 0, clientX: 10, clientY: 0, bubbles: true }));
    // clientX 远超 barRight+16 ⇒ armed
    document.dispatchEvent(new MouseEvent("mousemove", { buttons: 1, clientX: 9999, clientY: 100, bubbles: true }));
    const during = barTabText();
    named("d", "/c4");
    be.arrange(["a", "d", "b", "c"]);
    be.book.poke();
    await settleGroups();
    expect(barTabText(), "拖拽中被挡下：d 还没进栏").toEqual(during);
    expect(during.some((t) => t.includes("c4")), "前置：d 此刻不在栏里（否则下面那条恒真）").toBe(false);
    document.dispatchEvent(new MouseEvent("mouseup", { clientX: 9999, clientY: 100, bubbles: true }));
    expect(
      barTabText().map((t) => (t.match(/c\d/) ?? [""])[0]),
      "推迟不是丢弃：松手后栏里照推来的那一份摆出 d",
    ).toEqual(["c1", "c4", "c2", "c3"]);
  });
});


// ==========================================================================
// bg 会话平铺：拖拽 / 集合 / 落位对 bg tab 与普通 tab **行为相同**
//
// 守的要求：「后台（bg）会话不再自动挂到宿主下排成树：
//   删 `placeInTree` 树状挂载、`dragBlockOf` 拖拽例外、`.tab-bg` 那套；bg 会话就是普通 tab、平铺」；
// 「自动归组 / 自动固定 —— 手动建，不要自动，纯手动」。
//
// 形状：**同一组用例两种 tab 各跑**（`describe.each`）。「同 cwd 的那一颗」（`sub`）一跑是普通 tab、
//   一跑是 bg；期望是**同一份手写表**（不从实现生成）。宿主 `host` 与 `sub` 同 `(cwd, origin)` ——
//   正是旧树认「宿主 ＋ bg 子串」的那个布景，所以每一格在树还在时 bg 那一跑都会红（起步 `e4cc3c23` 现打）。
// ⚠ 标题不在本组里：`⚙ 任务名` 标题没要求删，两跑标题本来就不同。
// ==========================================================================
describe.each([
  ["普通 tab", false],
  ["bg tab", true],
])("同 cwd 的那一颗是%s ⇒ 落位 / 拖拽 / 集合与另一跑逐字相同", (_label, subKind) => {
  let tm: TabManager;
  let be: ReturnType<typeof groupBackend>;
  const order = (): string[] => home(tm).store.orderedIds;
  const seen = (): string[] => home(tm).bar.visibleOrder();
  const colsOf = (): TabGroup[] => home(tm).prefs.collections;
  /** `host` 与 `sub` 同 cwd；`other` 另一个项目。三颗按 `arriving` 的次序宣告。 */
  const arrive = (arriving: string[]): void => {
    for (const sid of arriving) {
      if (sid === "host") tm.createSkeletonTab("host", "/proj/a", LOCAL, false);
      if (sid === "sub") tm.createSkeletonTab("sub", "/proj/a", LOCAL, subKind);
      if (sid === "other") tm.createSkeletonTab("other", "/proj/z", LOCAL, false);
    }
  };
  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    tm = makeTM();
    be = groupBackend();
  });

  it("① 到达落位 == 到达序（不挂到同 cwd 那颗后面）", () => {
    arrive(["host", "other", "sub"]);
    expect(order()).toEqual(["host", "other", "sub"]);
    tm = makeTM();
    arrive(["sub", "other", "host"]);
    expect(order(), "先到的那颗不被后到的同 cwd 那颗拉走").toEqual(["sub", "other", "host"]);
  });

  it("② 真拖拽：拖 host 到最下面 ⇒ 只有 host 动", async () => {
    arrive(["host", "sub", "other"]);
    await be.connect(tm);
    (tm as unknown as { refreshTabBar: () => void }).refreshTabBar();
    const bar = document.body.firstElementChild as HTMLElement;
    const roots = [...(bar.querySelector(".tab-list") ?? bar).children].filter((e) => e.classList.contains("tab")) as HTMLElement[];
    roots.forEach((el, i) => {
      el.getBoundingClientRect = () =>
        ({ top: i * 40, height: 40, bottom: i * 40 + 40, left: 0, right: 100 }) as DOMRect;
    });
    expect(seen(), "前置：三颗按到达序").toEqual(["host", "sub", "other"]);
    roots[0].dispatchEvent(new MouseEvent("mousedown", { button: 0, clientX: 10, clientY: 0, bubbles: true }));
    document.dispatchEvent(new MouseEvent("mousemove", { buttons: 1, clientX: 10, clientY: 500, bubbles: true }));
    document.dispatchEvent(new MouseEvent("mouseup", { clientX: 10, clientY: 500, bubbles: true }));
    await settleGroups();
    expect(seen()).toEqual(["sub", "other", "host"]);
  });

  it("③ 拖 host `onto` other 成组 ⇒ 组里只有这两颗", async () => {
    arrive(["host", "sub", "other"]);
    await be.connect(tm);
    dropTabs(tm, "host", { is: "onto", item: { machine: LOCAL, sid: "other" } });
    await settleGroups();
    expect(colsOf().map((c) => membersOf(tm, c.id)), "组在目标那一格：目标在前、被拖的在后").toEqual([["other", "host"]]);
    expect(seen()).toEqual(["sub", "other", "host"]);
  });

  it("④ host 与 sub 同组，把 host 拖出组 ⇒ sub 留在组里", async () => {
    arrive(["host", "sub", "other"]);
    be.group("g1", "白天");
    await be.connect(tm);
    be.note(LOCAL, "host").groups = ["g1"];
    be.note(LOCAL, "sub").groups = ["g1"];
    be.book.poke();
    await settleGroups();
    dropTabs(tm, "host", END);
    await settleGroups();
    expect(colsOf().map((c) => [c.id, c.name])).toEqual([["g1", "白天"]]);
    expect(membersOf(tm, "g1")).toEqual(["sub"]);
    expect(seen()).toEqual(["sub", "other", "host"]);
  });

  it("⑤ 同 sid 后到一份 interactive 宣告（升格）⇒ 位置不动", () => {
    arrive(["host", "sub", "other"]);
    tm.createSkeletonTab("sub", "/proj/a", LOCAL, false);
    expect(home(tm).store.tabs.get("sub")!.background).toBe(false);
    expect(order()).toEqual(["host", "sub", "other"]);
  });
});
