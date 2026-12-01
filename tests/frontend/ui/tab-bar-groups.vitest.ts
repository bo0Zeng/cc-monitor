// 标签页的判据（vitest + jsdom，真 TabManager）：标签栏里的组：渲染 · 固定 · 落点 · 停 400ms 成组 · 组头 · 拖整组 · 键盘与右键「分组 ▸」· 组成块。
// 替身与夹具住 `tabs-rig-mocks.ts` · `tabs-rig.ts`（几份标签页判据共用）。

import { type Mock, describe, it, expect, vi, beforeEach, afterEach } from "vitest";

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
import { toast as showActionFailureToast, undoToast } from "../../../src/frontend/ui/kit/toast";
import { TabManager, type Tab } from "../../../src/frontend/ui/features/sessions/tabs";
import { DWELL_MS, DWELL_MOVE_PX, pickDrop } from "../../../src/frontend/ui/features/sessions/tab-drop";
import type { BarTo } from "../../../src/frontend/ui/generated/sessions/BarTo";
import type { Allow } from "../../../src/frontend/ui/generated/Allow";
import tg from "../../../src/frontend/ui/features/sessions/tab-group.module.css";
import { goldenFace, liveFace } from "../../test-support/session-faces";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { REPO_ROOT } from "../../test-support/repo-root.ts";
import { closeMenu } from "../../../src/frontend/ui/kit/menu";
import { noAskDialog } from "../../test-support/ask-dialog-driver.ts";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { dispatcher } from "../../../src/frontend/ui/keybindings/registry";
import { before, home, setGroups, groupMenuItem, membersOf, groupBackend, settleGroups, makeTM, cardOf } from "./tabs-rig";


// ===== 标签页集合的**渲染**那半 =====
describe("P7a-3 集合分组渲染", () => {
  let tm: TabManager;
  let bar: HTMLElement;
  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    tm = makeTM();
    bar = document.body.firstElementChild as HTMLElement;
  });
  const flushBar = (): void =>
    (tm as unknown as { refreshTabBar: () => void }).refreshTabBar();
  const setCols = (cols: { id: string; name: string; tabs?: string[] }[]): void => setGroups(tm, cols);
  const order = (): string[] => home(tm).store.orderedIds;

  it("★ P7a3-Y2：成员进它的组，非成员照常直接挂主栏", () => {
    tm.ensureTab("a", "/c1", "p", LOCAL);
    tm.ensureTab("b", "/c2", "p", LOCAL);
    tm.ensureTab("c", "/c3", "p", LOCAL);
    setCols([{ id: "g1", name: "白天", tabs: ["a", "c"] }]);
    flushBar();

    const group = bar.querySelector<HTMLElement>(".tab-group")!;
    expect(group, "组容器要在").toBeTruthy();
    expect(group.querySelector(".tab-group-name")!.textContent).toBe("白天");
    // 成员真的在组里（两个），非成员一个都不在。
    expect(group.querySelectorAll(".tab-group-list > .tab")).toHaveLength(2);
    // 非成员直挂主栏（不是任何组的子孙）。
    const loose = [...(bar.querySelector(".tab-list") ?? bar).children].filter((e) => e.classList.contains("tab"));
    expect(loose).toHaveLength(1);
  });

  // ── P-extra 组头就地改名（「组头就地 `<input>`：Enter 提交 / Esc 取消 / blur 提交」）──
  describe("P-extra 组头就地改名", () => {
    // 改名只经 `TabBarPrefs.renameGroup`（组表那一条补丁）⇒ 数它收到的 (id, 新名)。
    const renameWrites = (): { id: string; name: string }[] =>
      (home(tm).prefs.renameGroup as unknown as Mock).mock.calls.map((c) => ({ id: c[0] as string, name: c[1] as string }));
    let promptSpy: ReturnType<typeof vi.spyOn>;
    const open = (): HTMLInputElement => {
      tm.ensureTab("a", "/c1", "p", LOCAL);
      setCols([{ id: "g1", name: "白天", tabs: ["a"] }]);
      flushBar();
      home(tm).prefs.renameGroup = vi.fn().mockResolvedValue(undefined) as never;
      bar.querySelector<HTMLElement>(".tab-group-name")!.click();
      const input = bar.querySelector<HTMLInputElement>(".tab-group-head input")!;
      expect(input, "组头没换成输入框").toBeTruthy();
      return input;
    };
    const key = (el: HTMLElement, k: string): void => {
      el.dispatchEvent(new KeyboardEvent("keydown", { key: k, code: k, bubbles: true }));
    };
    beforeEach(() => {
      promptSpy = vi.spyOn(window, "prompt");
    });
    afterEach(() => {
      expect(promptSpy, "还在弹原生 window.prompt").not.toHaveBeenCalled();
      promptSpy.mockRestore();
    });

    it("点组头 ⇒ 就地输入框（初值 = 现名、聚焦、全选），名字按钮让位", () => {
      const input = open();
      expect(input.value).toBe("白天");
      expect(document.activeElement).toBe(input);
      expect([input.selectionStart, input.selectionEnd]).toEqual([0, 2]);
      expect(bar.querySelector<HTMLElement>(".tab-group-name")!.hidden).toBe(true);
      key(input, "Escape");
    });

    it("Enter 提交：恰写一次、写的是新名；输入框收起、名字按钮回来", () => {
      const input = open();
      input.value = "  夜里 ";
      key(input, "Enter");
      expect(renameWrites()).toEqual([{ id: "g1", name: "夜里" }]);
      expect(bar.querySelector(".tab-group-head input")).toBeNull();
      expect(bar.querySelector<HTMLElement>(".tab-group-name")!.hidden).toBe(false);
    });

    it("Esc 取消：零写、名字不变", () => {
      const input = open();
      input.value = "夜里";
      key(input, "Escape");
      expect(renameWrites()).toHaveLength(0);
      expect(bar.querySelector(".tab-group-head input")).toBeNull();
      expect(bar.querySelector(".tab-group-name")!.textContent).toBe("白天");
    });

    it("blur 提交", () => {
      const input = open();
      input.value = "傍晚";
      input.blur();
      expect(renameWrites()).toEqual([{ id: "g1", name: "傍晚" }]);
    });

    it("空名 / 与现名相同 ⇒ 不写（只认一次：Enter 之后的 blur 不再写）", () => {
      let input = open();
      input.value = "   ";
      key(input, "Enter");
      input = (bar.querySelector<HTMLElement>(".tab-group-name")!.click(),
      bar.querySelector<HTMLInputElement>(".tab-group-head input")!);
      input.value = "白天";
      key(input, "Enter");
      input.blur();
      expect(renameWrites()).toHaveLength(0);
    });
  });

  it("★★ P7a3-E：**没拉过集合的实例不许写集合** —— viewer 窗口会把用户已有的全冲掉", () => {
    // 撕离出来的 viewer 窗口也用 TabManager（`main.ts:938`，tab 栏由 .viewer-mode 隐藏），
    // 但它**从不 loadCollections** ⇒ `collections` 恒空。右键菜单里若还留着「新建集合…」，
    // 点一下就把「只含这一个」的列表写回 config.json —— 用户已有的集合全没了。
    // 同族先例就在旁边一行：「viewer 窗口共享 localStorage，禁写 last-active（防污染主窗口记忆）」。
    tm.ensureTab("a", "/c1", "p", LOCAL);
    flushBar();
    const root = [...(bar.querySelector(".tab-list") ?? bar).children].find((e) => e.classList.contains("tab")) as HTMLElement;
    root.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true }));
    const labels = [...document.querySelectorAll("[role=menu] button")].map(
      (e) => e.querySelector("[data-part=label]")?.textContent ?? "",
    );
    expect(labels.length, "菜单要真的开出来（否则本判据在空转）").toBeGreaterThan(0);
    expect(labels.join("|"), "没拉过集合就不给集合入口").not.toContain(copyText("tabMenu.collection.add"));
  });

  it("★ P7a3-E 反面：**拉过了就必须给入口**（否则「永远不给」也能过）", async () => {
    tm.ensureTab("a", "/c1", "p", LOCAL);
    await groupBackend().connect(tm); // 账是空的 ⇒ 集合为空，但「读到过」为真
    flushBar();
    const root = [...(bar.querySelector(".tab-list") ?? bar).children].find((e) => e.classList.contains("tab")) as HTMLElement;
    root.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true }));
    const labels = [...document.querySelectorAll("[role=menu] button")].map(
      (e) => e.querySelector("[data-part=label]")?.textContent ?? "",
    );
    expect(labels.join("|")).toContain(copyText("tabMenu.collection.add"));
  });

  it("右键「新建分组」⇒ 不问名字直接建「分组 N」，这个 tab 就在里面", async () => {
    tm.ensureTab("a", "/c1", "p", LOCAL);
    await groupBackend().connect(tm);
    flushBar();
    const root = [...(bar.querySelector(".tab-list") ?? bar).children].find((e) => e.classList.contains("tab")) as HTMLElement;
    root.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true }));
    const btn = [...document.querySelectorAll("[role=menu] button")].find(
      (e) => e.querySelector("[data-part=label]")?.textContent === copyText("tabMenu.collection.new"),
    ) as HTMLButtonElement | undefined;
    expect(btn, "菜单里要有「新建分组」（否则本判据在空转）").toBeTruthy();
    btn!.click();
    document.body.querySelectorAll("[role=menu]").forEach((n) => n.remove());
    expect(noAskDialog(), "不问名字").toBe(true);
    await settleGroups();
    const gid = home(tm).store.tabs.get("a")!.group;
    expect(home(tm).prefs.collections.find((c) => c.id === gid)?.name, "建了「分组 N」").toBe(copyText("tabDrop.group.defaultName", { n: 1 }));
  });

  // 成员上界随成员名单一起作废 ⇒ 原「那一组满了 ⇒ 说一句」一格删了（被测的东西不在了）；
  //   换成「加入 / 移出就是改这个 tab 自己的组 id」正反各一格。
  it("〔GRP1〕右键「加入集合 › 某组」⇒ 这个 tab 的 `group` 就是那一组、一句话都不说；「移出」⇒ 回到散 tab", async () => {
    tm.ensureTab("a", "/c1", "p", LOCAL);
    tm.ensureTab("b", "/c2", "p", LOCAL);
    const be = groupBackend();
    be.group("g", "白天");
    be.note(LOCAL, "b").groups = ["g"];
    await be.connect(tm);
    const click = (sid: string, label: string): void => {
      flushBar();
      const root = home(tm).bar.tabButtons.get(sid)!.root;
      root.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true }));
      const btn = [...document.querySelectorAll("[role=menu] button")].find(
        (e) => e.querySelector("[data-part=label]")?.textContent === label,
      ) as HTMLButtonElement | undefined;
      expect(btn, `菜单里要有「${label}」（否则本判据在空转）`).toBeTruthy();
      btn!.click();
      document.body.querySelectorAll("[role=menu]").forEach((n) => n.remove());
    };
    click("a", "白天");
    await settleGroups();
    expect(showActionFailureToast).not.toHaveBeenCalled();
    expect(membersOf(tm, "g"), "a 该进组、排最后（b 原本就在）").toEqual(["b", "a"]);
    click("a", copyText("tabMenu.collection.remove"));
    await settleGroups();
    expect(membersOf(tm, "g"), "移出只动 a").toEqual(["b"]);
    expect(home(tm).store.tabs.get("a")!.group).toBeNull();
  });

  it("★ 组与散的混排：组在它第一个组员那一格（不再整块排在散的前面）", () => {
    tm.ensureTab("b", "/c2", "p", LOCAL); // 散的，先到
    tm.ensureTab("a", "/c1", "p", LOCAL); // 归组
    tm.ensureTab("c", "/c3", "p", LOCAL); // 散的，后到
    setCols([{ id: "g1", name: "白天", tabs: ["a"] }]);
    flushBar();
    const kids = [...(bar.querySelector(".tab-list") ?? bar).children];
    const kind = (e: Element): string => (e.classList.contains("tab-group") ? "G" : e.classList.contains("tab") ? "t" : "");
    expect(kids.map(kind).join(""), "散的 b · 组（a）· 散的 c").toBe("tGt");
    expect(home(tm).bar.visibleOrder()).toEqual(["b", "a", "c"]);
  });


  it("★ P7a3-Y3：解散集合**一个会话都不许少**（交组的账，推回来那一份里组没了）", async () => {
    tm.ensureTab("a", "/c1", "p", LOCAL);
    tm.ensureTab("b", "/c2", "p", LOCAL);
    const be = groupBackend();
    be.group("g1", "白天");
    be.note(LOCAL, "a").groups = ["g1"];
    await be.connect(tm);
    flushBar();
    const before = [...order()];
    expect(bar.querySelector(".tab-group")).toBeTruthy();

    (bar.querySelector(".tab-group-more") as HTMLButtonElement).click();
    groupMenuItem(copyText("tabMenu.group.dissolve")).click();
    await settleGroups();
    flushBar();
    // 「没删掉会话」是**没有发生的事** ⇒ 钉逐项相等，不是钉「没崩」。
    expect(order(), "集合是个视图，不是容器").toEqual(before);
    expect(bar.querySelector(".tab-group"), "组容器该没了").toBeNull();
    expect([...(bar.querySelector(".tab-list") ?? bar).children].filter((e) => e.classList.contains("tab"))).toHaveLength(2);
    expect(home(tm).store.tabs.get("a")!.group, "解散 ⇒ 组员回到散 tab").toBeNull();
  });

  // 组画不画只照 `bar`：栏上那一组里一条标签都没有（重启后组员还没到）⇒ 组头不画。
  it("栏上一条组员都没有的组不画组头（组表里有它也不画）", () => {
    tm.ensureTab("a", "/c1", "p", LOCAL);
    setCols([{ id: "g1", name: "空的" }]);
    flushBar();
    expect(bar.querySelector(".tab-group")).toBeNull();
    expect(home(tm).bar.visibleOrder()).toEqual(["a"]);
  });
});


// ==========================================================================
// 固定（pinned）—— 「关了 app 再打开它还在」
//
// `§B.3` 的承重：它**必须是正交的一维**，不能做成 `TabStatus` 的第三态 ——
//   因为 `archived + pinned` 才是用户的主用例（固定住一个已经跑完的会话）。
// 固定是会话注解（住会话那一台，`history/groups.rs`）：这一组的后端是替身 `groupBackend`（照那几条命令的形状），
//   「交没交到那台」是**看替身里那条会话的注解**，不是「有没有调过某个函数」。
// ==========================================================================
describe("步 17·B 固定：交那台 · 复活 · 正交", () => {
  let tm: TabManager;
  let be: ReturnType<typeof groupBackend>;
  const tabOf = (sid: string): Tab => home(tm).store.tabs.get(sid)!;

  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    document.body.querySelectorAll("[role=menu]").forEach((n) => n.remove());
    vi.mocked(invoke).mockImplementation(withHistoryReads(() => Promise.resolve(undefined)));
    tm = makeTM();
    be = groupBackend();
  });

  it("🔴 量具自检：替身里固定的那条真的被读进来（不过这格，下面全是空转）", async () => {
    be.note(LOCAL, "写进去的").pinned = true;
    await be.connect(tm);
    expect(home(tm).store.tabs.has("写进去的"), "账上的东西没被读进来 ⇒ 下面的复活判据全是空转").toBe(true);
    await be.book.again(); // 幂等：再读一次不该多出东西
    expect(home(tm).store.orderedIds).toEqual(["写进去的"]);
  });

  it("复活：账上一条固定、没有标签 ⇒ 照那台给的那几格造出一个骨架 tab，字段逐个对拍", async () => {
    const m = be.note(LOCAL, "s1");
    m.pinned = true;
    m.facts = { title: "存下来的标题", cwd: "/home/u/proj", record: "/p/s1.jsonl", account: "work", bg: false, at: 1700000000000 };
    await be.connect(tm);
    const t = tabOf("s1");
    // 〔说不清〕没人说过它 ⇒ **说不清**；清单报完了也不替那台下结论：去向只由那台答。
    expect(t.face, "没人说过它 ⇒ 不画点，不许说成已结束").toBeNull();
    tm.markOriginSeen(LOCAL);
    expect(t.face, "清单报完了不替那台下结论").toBeNull();
    tm.onFace("s1", goldenFace("ended"));
    expect(t.face?.dot, "那台答了已结束 ⇒ 已结束").toBe("ended");
    expect(t.pinned, "复活出来的当然是固定的").toBe(true);
    expect(t.title, "🔴 标题照那台给的 —— 不等读文件").toBe("存下来的标题");
    expect(t.parentPath, "记录路径是复活的必需品，没落到 tab 上等于白给").toBe("/p/s1.jsonl");
    expect(t.projectDir).toBe("/home/u/proj");
  });

  it("🔴 账上那条**已经活着**时：只补 `pinned`，`status` 一个字不碰", async () => {
    tm.ensureTab("s1", "/c", "/real.jsonl", LOCAL);
    be.note(LOCAL, "s1").pinned = true;
    await be.connect(tm);
    expect(tabOf("s1").face?.dot, "🔴 把活着的会话按成已结束了").toBe("running");
    expect(tabOf("s1").pinned).toBe(true);
    expect(tabOf("s1").parentPath, "活着那条的真路径不许被账上的覆盖").toBe("/real.jsonl");
  });

  it("固定住会话那一台：固定一个远端的 tab ⇒ 那台那条注解收到 `pinned`（本机那台一条都不收）", async () => {
    await be.connect(tm);
    tm.ensureTab("s1", "/home/u/proj", "/p/s1.jsonl", "devbox");
    tm.togglePin("s1");
    await settleGroups();
    expect(be.note("devbox", "s1").pinned).toBe(true);
    expect(be.calls.filter((c) => c[1] === "history-annotate").map((c) => c[0])).toEqual(["devbox"]);
  });

  it("`togglePin` ⇒ 内存翻转 ＋ **那台的注解真的翻过去**", async () => {
    await be.connect(tm);
    tm.ensureTab("s1", "/home/u/proj", "/p/s1.jsonl", LOCAL);
    tm.togglePin("s1");
    await settleGroups();
    expect(tabOf("s1").pinned).toBe(true);
    expect(be.note(LOCAL, "s1").pinned).toBe(true);
    tm.togglePin("s1");
    await settleGroups();
    expect(tabOf("s1").pinned).toBe(false);
    expect(be.note(LOCAL, "s1").pinned, "取消固定之后那台还留着 ⇒ 下次启动它又回来了").toBe(false);
  });

  it("★ 取消固定：那台回包成了才出「已取消固定」［撤销］；那台拒了 ⇒ 全程没有那一条、行回到固定（A2-17-7-3）", async () => {
    await be.connect(tm);
    tm.ensureTab("s1", "/home/u/proj", "/p/s1.jsonl", LOCAL);
    tm.togglePin("s1");
    await settleGroups();
    const unpinned = copyText("tabBar.unpinned.toast", { title: tabOf("s1").title });
    const said = (): string[] => vi.mocked(undoToast).mock.calls.map((c) => c[0]).filter((t) => t === unpinned);
    vi.mocked(undoToast).mockClear();
    be.refuse.pin = true;
    tm.togglePin("s1");
    expect(said(), "回包之前不出").toEqual([]);
    await settleGroups();
    expect(said()).toEqual([]);
    expect(tabOf("s1").pinned, "拒了 ⇒ 重读那台、回到固定").toBe(true);
    be.refuse.pin = false;
    tm.togglePin("s1");
    expect(said()).toEqual([]);
    await settleGroups();
    expect(said()).toEqual([unpinned]);
  });

  it("🔴 没接组的账的实例（撕离出来的查看窗）：`togglePin` 什么都不做", async () => {
    tm.ensureTab("s1", "/c", "p", LOCAL);
    tm.togglePin("s1");
    await settleGroups();
    expect(tabOf("s1").pinned, "没资格就不许改内存").toBe(false);
    expect(be.calls, "没接账就一条都不交").toEqual([]);
  });

  it("`closeTab` 一个固定的灰 tab ⇒ 那台那条取消固定（点了 × 就不该第二天还在）", async () => {
    await be.connect(tm);
    tm.ensureTab("s1", "/c", "/p/s1.jsonl", LOCAL);
    tm.togglePin("s1");
    await settleGroups();
    expect(be.note(LOCAL, "s1").pinned).toBe(true);
    tm.onFace("s1", goldenFace("ended"));
    vi.useFakeTimers();
    try {
      tm.closeTab("s1");
      await vi.advanceTimersByTimeAsync(10_000);
    } finally {
      vi.useRealTimers();
    }
    await settleGroups();
    expect(be.note(LOCAL, "s1").pinned, "关掉了还固定着 ⇒ 下次开 app 它又回来了").toBe(false);
    expect(home(tm).store.tabs.has("s1"), "取消固定以后账重读一次，关掉的不许又复活").toBe(false);
  });

  it("🔴 正交：`archived` 与 `pinned` **同时成立**（`§B.3` 的主用例）", async () => {
    await be.connect(tm);
    tm.ensureTab("s1", "/c", "p", LOCAL);
    tm.togglePin("s1"); // live 也能 pin（`§B.3b`：效果等它变灰才显现）
    expect(tabOf("s1").face?.dot).toBe("running");
    expect(tabOf("s1").pinned).toBe(true);
    tm.onFace("s1", goldenFace("ended"));
    expect(tabOf("s1").face?.dot, "四种组合的第四格 —— pin 唯一真正生效的那一格").toBe("ended");
    expect(tabOf("s1").pinned, "🔴 归档把 pin 冲掉了 ⇒ 正交性破了，主用例没了").toBe(true);
  });

  it("🔴 `§B.3b`：固定**不影响位置** —— `orderedIds` 一个字不许动", async () => {
    await be.connect(tm);
    for (const s of ["a", "b", "c"]) tm.ensureTab(s, "/c", "p", LOCAL);
    const before = [...home(tm).store.orderedIds];
    tm.togglePin("b"); // 固定中间那个
    expect(home(tm).store.orderedIds, "有人把固定的排到前面去了 —— 那是被 `§B.3b` 删掉的「固定区」").toEqual(before);
    expect(before).toEqual(["a", "b", "c"]);
  });

  it("📌 角标：`.tab.pinned` 跟着 `Tab.pinned` 走，且角标元素真的在（正反两控）", async () => {
    await be.connect(tm);
    tm.ensureTab("s1", "/c", "p", LOCAL);
    const root = home(tm).bar.tabButtons.get("s1")!.root;
    expect(root.classList.contains("pinned"), "还没固定就显角标 ⇒ 这个类没在跟着值走").toBe(false);
    tm.togglePin("s1");
    expect(root.classList.contains("pinned"), "固定了却不显 —— 用户看不出哪些是固定的").toBe(true);
    expect(root.querySelector(".tab-pin svg"), "角标元素不在 / 不是图标件（Phosphor 图钉）").not.toBeNull();
  });

  it("右键菜单：那一项的文案跟着状态翻转；没资格时整项不出现", async () => {
    const rightClick = (sid: string): void => {
      home(tm)
        .bar.tabButtons.get(sid)!
        .root.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, clientX: 5, clientY: 5 }));
    };
    const labels = (): string[] =>
      [...(document.body.querySelector("[role=menu]")?.querySelectorAll("[role^=menuitem]") ?? [])].map(
        (b) => b.querySelector("[data-part=label]")?.textContent ?? "",
      );

    tm.ensureTab("s1", "/c", "p", LOCAL);
    rightClick("s1");
    expect(labels(), "🔴 没读到账就给入口").not.toContain(copyText("tabMenu.pin.pin"));

    await be.connect(tm);
    rightClick("s1");
    expect(labels()).toContain(copyText("tabMenu.pin.pin"));
    (
      [...document.body.querySelectorAll("[role^=menuitem]")].find(
        (b) => b.querySelector("[data-part=label]")?.textContent === copyText("tabMenu.pin.pin"),
      ) as HTMLButtonElement
    ).click();
    expect(tabOf("s1").pinned, "菜单项点了没反应").toBe(true);
    rightClick("s1");
    expect(labels(), "已经固定了还显「固定此标签」⇒ 用户没法取消").toContain(copyText("tabMenu.pin.unpin"));
  });

  it("🔴 `§B.6` 第一格：复活出来的空 tab 里**有话说**，两种情形两种话（正反两控）", async () => {
    be.note(LOCAL, "ok").pinned = true;
    const bad = be.note(LOCAL, "bad");
    bad.pinned = true;
    bad.facts = { ...bad.facts, record: null };
    await be.connect(tm);
    const hintOf = (sid: string): HTMLElement => tabOf(sid).streamEl.querySelector(".pin-revived-hint") as HTMLElement;

    expect(hintOf("ok"), "复活的 tab 里一片空白 —— 那与坏了没有区别").toBeTruthy();
    expect(hintOf("ok").querySelector(".pin-revived-hint-btn")?.textContent).toBe(copyText("history.row.resume"));
    expect(hintOf("bad").querySelector("strong")?.textContent, "记录已不在的要提示「这个会话没有留下记录」").toBe(
      copyText("sessionState.pinnedEmpty.head"),
    );
    expect(hintOf("bad").querySelector(".pin-revived-hint-btn"), "🔴 没有记录还给一个 Resume 按钮 ⇒ 点了必失败").toBeNull();
  });

  it("resume 真接上了（那台发来活着的脸）⇒ 那块空态提示自己走掉", async () => {
    be.note(LOCAL, "s1").pinned = true;
    await be.connect(tm);
    expect(tabOf("s1").streamEl.querySelector(".pin-revived-hint")).toBeTruthy();
    tm.onFace("s1", liveFace("working", true));
    expect(tabOf("s1").streamEl.querySelector(".pin-revived-hint"), "会话已经活了，那块「只能 resume」的话还挂在内容上面").toBeNull();
  });
});


// 落点与停留的纯判定住 `tab-drop.ts`（判据在 `tab-bar-from-bar.vitest.ts`）；这里只打接到真 DOM 上那一半。
// ==========================================================================
// 手势接到真 DOM 上那一半：`§D.2` 的两个缺口是不是真的堵上了
// ==========================================================================
describe("步 17·D ③ 组里的 tab 真的参与落点（`§D.2` 缺口一）", () => {
  let tm: TabManager;
  let bar: HTMLElement;
  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    tm = makeTM();
    bar = document.body.firstElementChild as HTMLElement;
  });

  it("🔴 量具自检 ＋ 正题：`measureRows()` 量到的标签页 == 栏里所有 tab（**含组里的**），组头也量", () => {
    tm.ensureTab("a", "/c1", "p", LOCAL);
    tm.ensureTab("b", "/c1", "p", LOCAL);
    setGroups(tm, [{ id: "g1", name: "白天", tabs: ["b"] }]);
    home(tm).prefs.collectionsLoaded = true;
    (tm as unknown as { refreshTabBar: () => void }).refreshTabBar();

    // jsdom 的 `getBoundingClientRect` 恒回全 0 ⇒ 先给每个按钮钉一个真读数，
    // 否则下面量到的「高度」全是 0，落点判定看起来正常其实没在量任何东西。
    const stub = (sid: string, top: number): void => {
      const el = home(tm).bar.tabButtons.get(sid)!.root;
      el.getBoundingClientRect = (): DOMRect => ({ top, height: 28, bottom: top + 28 }) as DOMRect;
    };
    stub("b", 0); // 组容器排在前面
    stub("a", 28);

    const all = home(tm).bar.measureRows();
    expect(all.flatMap((r) => (r.kind === "head" ? [r.gid] : [])), "组头也是一行（落在组头 ＝ 进组）").toEqual(["g1"]);
    const rects = all.filter((r) => r.kind === "tab");
    expect(
      rects.flatMap((r) => (r.kind === "tab" ? [r.sid] : [])).sort(),
      "🔴 `parentElement !== barEl` 那道过滤还在 ⇒ 组里的 b 量不到 ⇒ 拖不进也拖不出组",
    ).toEqual(["a", "b"]);
    expect(rects.every((r) => r.height === 28), "量具自检：高度得是真读数，不是 jsdom 的 0").toBe(
      true,
    );
    // 组容器是 barEl 的子树 —— 这一句钉住「参与」的原因是 contains，不是别的巧合。
    expect(bar.contains(home(tm).bar.tabButtons.get("b")!.root)).toBe(true);
    expect(home(tm).bar.tabButtons.get("b")!.root.parentElement).not.toBe(bar);
  });
});



// ==========================================================================
// 停留计时器**真的接在拖拽上** —— 一次完整的假手势
//
// 🔴 这一格买的是上面那些纯函数买不到的东西：`§D.4` 的整个推理建立在
//    「**指针停住之后 `mousemove` 就不再来了**」这件事上 ⇒ 必须有计时器。
//    一个只在 `mousemove` 里数时间的实现，纯函数那几格**全绿**，而手势根本不存在。
// ==========================================================================
describe("步 17·D ⑤ 中间一半停 400ms 才成组（假手势打真事件链）", () => {
  let tm: TabManager;
  const rootOf = (sid: string): HTMLElement => home(tm).bar.tabButtons.get(sid)!.root;
  /** jsdom 的 `getBoundingClientRect` 恒回全 0 ⇒ 不钉读数的话「压在谁身上」永远答第一个。 */
  const stubRect = (sid: string, top: number): void => {
    rootOf(sid).getBoundingClientRect = (): DOMRect =>
      ({ top, height: 28, bottom: top + 28 }) as DOMRect;
  };
  const move = (y: number): void => {
    document.dispatchEvent(
      new MouseEvent("mousemove", { buttons: 1, clientX: 0, clientY: y, bubbles: true }),
    );
  };

  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    vi.useFakeTimers();
    tm = makeTM();
    home(tm).prefs.collectionsLoaded = true;
    tm.ensureTab("a", "/home/u/proj/x", "p", LOCAL);
    tm.ensureTab("b", "/home/u/proj/y", "p", LOCAL);
    (tm as unknown as { refreshTabBar: () => void }).refreshTabBar();
    stubRect("a", 0);
    stubRect("b", 28);
    // 起拖：先按下，再越过 6px 阈值。
    rootOf("a").dispatchEvent(
      new MouseEvent("mousedown", { button: 0, buttons: 1, clientX: 0, clientY: 5, bubbles: true }),
    );
  });
  afterEach(() => {
    document.dispatchEvent(new MouseEvent("mouseup", { bubbles: true }));
    vi.useRealTimers();
    document.body.querySelectorAll(".tab-drag-ghost").forEach((n) => n.remove());
  });

  const lineShown = (): boolean => {
    const l = document.body.querySelector<HTMLElement>(`.${tg.dropLine}`);
    return l !== null && !l.hidden;
  };

  it("🔴 不到 400ms 是插入，满了才翻成 `onto`（时间这一维真的在承重）", () => {
    move(40); // 落在 b 的中间一半、偏上 ⇒ 先当插入（b 之前）
    expect(lineShown(), "落点指示没出来 ⇒ 这一格在空转").toBe(true);
    expect(rootOf("b").classList.contains("drop-onto"), "还没压够就成组 = `§D.4` 要避的误触").toBe(
      false,
    );

    vi.advanceTimersByTime(DWELL_MS - 1);
    expect(rootOf("b").classList.contains("drop-onto"), "差 1ms 就翻 ⇒ 门槛是假的").toBe(false);

    vi.advanceTimersByTime(1);
    expect(
      rootOf("b").classList.contains("drop-onto"),
      "🔴 压满 400ms 还不成组 —— 指针停住之后没有 `mousemove` 了，没有计时器这件事就永远不发生",
    ).toBe(true);
    expect(lineShown(), "插入线与目标框不许同时挂着").toBe(false);
    expect(rootOf("b").textContent, "右侧小标签写松手会发生什么").toContain(copyText("tabDrop.pill.found"));
  });

  it("攒满之后抖一下（>4px）⇒ 退回插入（可逆）", () => {
    move(40);
    vi.advanceTimersByTime(DWELL_MS);
    expect(rootOf("b").classList.contains("drop-onto")).toBe(true);
    move(40 + DWELL_MOVE_PX + 1);
    expect(rootOf("b").classList.contains("drop-onto"), "抖过 4px 还锁在 `onto` 上 ⇒ 不可逆").toBe(
      false,
    );
  });

  it("松手在 `onto` 态 ⇒ 真的交出「落在 b 身上起新组」那一句（手势整条链走通，不是只改了个 class）", () => {
    const sent = vi.spyOn(home(tm).prefs, "barMove").mockResolvedValue(null);
    move(40);
    vi.advanceTimersByTime(DWELL_MS);
    document.dispatchEvent(new MouseEvent("mouseup", { bubbles: true }));
    expect(sent.mock.calls, "松手了却没交 ⇒ 视觉反馈与真实后果脱钩（比没做更坏）").toEqual([[{ is: "tabs", items: [{ machine: LOCAL, sid: "a" }] }, { is: "onto", item: { machine: LOCAL, sid: "b" } }]]);
  });

  it("🔴 松手早于 400ms ⇒ 计时器必须**已经被清掉**（数在飞的定时器，不是只看后果）", () => {
    // ⚠ 这一格最初写成「松手后再快进，`.drop-onto` 不许出现」—— 死值验刀 21 实测**杀不掉**：
    //   计时器回调里那道 `if (!cur) return` 已经把后果挡住了，于是「清没清」看不出来。
    //   ⇒ 改成直接数在飞的定时器：那才是「悬空引线」这条性质本身。
    const base = vi.getTimerCount();
    move(40);
    expect(vi.getTimerCount(), "停留计时器根本没排上 ⇒ 这一格在空转").toBe(base + 1);

    document.dispatchEvent(new MouseEvent("mouseup", { bubbles: true }));
    expect(
      vi.getTimerCount(),
      "🔴 拖拽收尾了，停留计时器还挂在那儿 —— 一条悬空引线（同 `pendingMenuTimers` 那条教训）",
    ).toBe(base);

    vi.advanceTimersByTime(DWELL_MS * 4);
    expect(rootOf("b").classList.contains("drop-onto"), "更不该事后翻成组").toBe(false);
    expect(home(tm).prefs.collections, "更不该无中生有地建组").toEqual([]);
  });
  it("🔴 停在一行的上 / 下 1/4 永远只插入：不攒停留、停多久都不建组", () => {
    const base = vi.getTimerCount();
    move(30); // b 的上 1/4
    expect(vi.getTimerCount(), "上 1/4 不排停留计时器").toBe(base);
    vi.advanceTimersByTime(DWELL_MS * 3);
    expect(rootOf("b").classList.contains("drop-onto")).toBe(false);
    expect(lineShown()).toBe(true);
  });

  it("拖的时候按 Esc ＝ 取消：什么都不变、线与影子都收掉", () => {
    dispatcher.applyOverrides({});
    dispatcher.start();
    move(40);
    vi.advanceTimersByTime(DWELL_MS);
    window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true }));
    expect(document.body.querySelector(".tab-drag-ghost"), "影子收掉").toBeNull();
    expect(rootOf("b").classList.contains("drop-onto")).toBe(false);
    document.dispatchEvent(new MouseEvent("mouseup", { bubbles: true }));
    expect(home(tm).prefs.collections, "取消之后松手不建组").toEqual([]);
    expect(home(tm).store.orderedIds).toEqual(["a", "b"]);
  });

  it("往上 / 下 / 左拖出栏 ＝ 取消：影子写「松开取消」，松手什么都不变", () => {
    const bar = document.body.firstElementChild as HTMLElement;
    bar.getBoundingClientRect = (): DOMRect => ({ left: 0, right: 260, top: 0, bottom: 600, width: 260, height: 600 }) as DOMRect;
    document.dispatchEvent(new MouseEvent("mouseup", { bubbles: true })); // 收掉 beforeEach 起的那一次（它量的是没钉过的栏）
    rootOf("b").dispatchEvent(new MouseEvent("mousedown", { button: 0, buttons: 1, clientX: 10, clientY: 40, bubbles: true }));
    document.dispatchEvent(new MouseEvent("mousemove", { buttons: 1, clientX: 10, clientY: 2, bubbles: true }));
    expect(lineShown(), "栏内照常指示").toBe(true);
    document.dispatchEvent(new MouseEvent("mousemove", { buttons: 1, clientX: 10, clientY: 900, bubbles: true }));
    expect(document.body.querySelector(".tab-drag-ghost")!.textContent).toBe(copyText("tabDrop.ghost.cancel"));
    expect(lineShown(), "出栏不画插入线").toBe(false);
    document.dispatchEvent(new MouseEvent("mouseup", { clientX: 10, clientY: 900, bubbles: true }));
    expect(home(tm).store.orderedIds, "松手什么都不变").toEqual(["a", "b"]);
  });
});


// ==========================================================================
// 组头：收起 / 展开（落盘）· 组员数 · 收着时汇总 · 「⋯」菜单 · 跳到收着的组里自动展开 · 数字键跳过收着的
// ==========================================================================
describe("组头", () => {
  let tm: TabManager;
  let bar: HTMLElement;
  const flushBar = (): void => (tm as unknown as { refreshTabBar: () => void }).refreshTabBar();
  const head = (): HTMLElement => bar.querySelector<HTMLElement>(".tab-group-head")!;
  const collapsed = (): boolean => bar.querySelector<HTMLElement>(".tab-group")!.classList.contains("is-collapsed");
  beforeEach(() => {
    vi.clearAllMocks();
    closeMenu();
    tm = makeTM();
    bar = document.body.firstElementChild as HTMLElement;
    home(tm).prefs.collectionsLoaded = true;
    for (const sid of ["x", "a", "b", "c", "y"]) tm.ensureTab(sid, `/w/${sid}`, "p", LOCAL);
    setGroups(tm, [{ id: "g", name: "订单", tabs: ["a", "b", "c"] }]);
    // 组头那几颗是后端数好的（`groups-read` 的 `counts`），界面照画。
    home(tm).prefs.collections[0].counts = [
      { dot: "needs-you", n: 1, word: goldenFace("live-needs-you-tmux").name, text: "核心·需手动 1" },
      { dot: "running", n: 1, word: goldenFace("live-working-plain").name, text: "核心·在跑 1" },
    ];
    home(tm).store.tabs.get("a")!.face = liveFace("needs_you");
    home(tm).store.tabs.get("b")!.face = liveFace("working");
    home(tm).store.tabs.get("c")!.face = liveFace("idle");
    tm.switchTo("x");
    flushBar();
  });
  afterEach(() => closeMenu());

  it("组头：名字 · 组员数；点 ⌄ 收起（落盘）⇒ 组员藏起、汇总出「等你 1 · 在跑 1」；再点展开、汇总收掉", () => {
    expect(head().querySelector(".tab-group-name")!.textContent).toBe("订单");
    expect(head().querySelector(".tab-group-count")!.textContent).toBe("3");
    expect(head().querySelector(".tab-group-sum")!.textContent, "展开时不汇总").toBe("");
    head().querySelector<HTMLElement>(".tab-group-caret")!.click();
    expect(collapsed()).toBe(true);
    expect(home(tm).prefs.collections[0].collapsed, "收着记在组上（落盘那一格）").toBe(true);
    expect(head().querySelector(".tab-group-sum")!.textContent).toBe(
      "核心·需手动 1" + "核心·在跑 1", // 照抄后端写好的那一句
    );
    expect(head().querySelector(".tab-group-caret")!.getAttribute("aria-expanded")).toBe("false");
    head().querySelector<HTMLElement>(".tab-group-caret")!.click();
    expect(collapsed()).toBe(false);
    expect(home(tm).prefs.collections[0].collapsed).toBeUndefined();
    expect(head().querySelector(".tab-group-sum")!.textContent).toBe("");
  });

  it("点组头空白处 ＝ 收起 / 展开；点名字 ＝ 改名（不收起）", () => {
    head().querySelector<HTMLElement>(".tab-group-sp")!.click();
    expect(collapsed()).toBe(true);
    head().querySelector<HTMLElement>(".tab-group-name")!.click();
    expect(collapsed(), "点名字不切收展").toBe(true);
    expect(head().querySelector("input"), "名字框打开").not.toBeNull();
  });

  it("数字键 · ] [ 跳过收着的组里的；关掉邻居不落进收着的组", () => {
    head().querySelector<HTMLElement>(".tab-group-caret")!.click();
    expect(home(tm).bar.navOrder()).toEqual(["x", "y"]);
    tm.jumpToIndex(2);
    expect(home(tm).store.activeId, "第 2 个是 y（a b c 收着）").toBe("y");
    tm.cycleActive(-1);
    expect(home(tm).store.activeId).toBe("x");
  });

  it("切到收着的组里的那一个（Ctrl+J · 命令面板 · 通知都走这里）⇒ 那个组展开；当前在收着的组里 ⇒ 组头左边一道 accent", () => {
    head().querySelector<HTMLElement>(".tab-group-caret")!.click();
    tm.switchTo("a");
    expect(collapsed(), "跳进去 ⇒ 展开").toBe(false);
    head().querySelector<HTMLElement>(".tab-group-caret")!.click();
    expect(head().classList.contains("is-current"), "当前标签页在收着的组里").toBe(true);
    tm.switchTo("x");
    expect(head().classList.contains("is-current")).toBe(false);
  });

  it("「⋯」菜单：改名 · 收起 · 全部收起 · 全部展开 · 在计划中查看本组接手的块 · 关闭组里已结束的（n，0 时灰）· 解散分组", () => {
    head().querySelector<HTMLElement>(".tab-group-more")!.click();
    const labels = [...document.body.querySelectorAll("[role=menu] [role^=menuitem]")].map((b) => b.textContent ?? "");
    expect(labels.map((l) => l.split("\n")[0])).toEqual([
      copyText("rsFilewinWriteops.label.rename"),
      copyText("kit.dock.close"),
      copyText("tabMenu.group.collapseAll"),
      copyText("history.list.expandAll"),
      copyText("tabMenu.group.inPlan"),
      copyText("sessionState.closeEnded.inGroup", { n: 0 }),
      copyText("tabMenu.group.dissolve"),
    ]);
    expect((groupMenuItem(copyText("sessionState.closeEnded.inGroup", { n: 0 })) as HTMLButtonElement).disabled, "一个已结束的都没有 ⇒ 灰").toBe(true);
    groupMenuItem(copyText("tabMenu.group.collapseAll")).click();
    expect(collapsed()).toBe(true);
  });

  it("关闭组里已结束的：一次关掉、一条「已关闭 N 个［撤销］」；撤销 ⇒ 原位放回", () => {
    tm.onFace("a", goldenFace("ended"));
    tm.onFace("c", goldenFace("ended"));
    flushBar();
    head().querySelector<HTMLElement>(".tab-group-more")!.click();
    groupMenuItem(copyText("sessionState.closeEnded.inGroup", { n: 2 })).click();
    expect(home(tm).store.orderedIds).toEqual(["x", "b", "y"]);
    expect(vi.mocked(undoToast).mock.calls.map((c) => c[0])).toEqual([copyText("tabBar.close.doneMany", { n: 2 })]);
    vi.mocked(undoToast).mock.calls[0][1]();
    expect(home(tm).store.orderedIds).toEqual(["x", "a", "b", "c", "y"]);
    expect(membersOf(tm, "g")).toEqual(["a", "b", "c"]);
  });

  it("「移到顶层」照组的账 `can.top` 出、照它灰：账里有 `parent` 没有 `can.top` ⇒ 没有这一项", () => {
    const YES = { can: "yes" } as const;
    const set = (top?: Allow): void => {
      const c = home(tm).prefs.collections[0];
      home(tm).prefs.collections[0] = { ...c, parent: "p", can: { rename: YES, dissolve: YES, nest: YES, ...(top !== undefined ? { top } : {}) } };
    };
    const open = (): string[] => {
      closeMenu();
      head().querySelector<HTMLElement>(".tab-group-more")!.click();
      return [...document.body.querySelectorAll("[role=menu] [role^=menuitem]")].map((b) => (b.textContent ?? "").split("\n")[0]);
    };
    set();
    expect(open(), "出不出只照 can.top，不看 parent").not.toContain(copyText("tabMenu.group.nestTop"));
    set(YES);
    expect(open()).toContain(copyText("tabMenu.group.nestTop"));
    expect((groupMenuItem(copyText("tabMenu.group.nestTop")) as HTMLButtonElement).disabled).toBe(false);
    set({ can: "no", why: "那一句" });
    open();
    expect((groupMenuItem(copyText("tabMenu.group.nestTop")) as HTMLButtonElement).disabled, "can.top 说不能 ⇒ 灰").toBe(true);
  });

  it("拖整组落到顶层：照组的账 `can.top`（拖的那一份里 `top`），不照 `parent` ＋ `can.nest` 自己判", () => {
    const rects = [
      { kind: "tab", sid: "a", origin: LOCAL, indent: 0, top: 0, height: 30 },
      { kind: "head", gid: "g1", indent: 0, parent: null, top: 30, height: 30 },
      { kind: "head", gid: "g2", indent: 1, parent: "g1", top: 60, height: 30 },
      { kind: "tab", sid: "c", origin: LOCAL, gid: "g2", indent: 2, top: 90, height: 30 },
    ] as Parameters<typeof pickDrop>[0];
    const g2 = { kind: "group", gid: "g2", parent: "g1", into: [], nest: true } as const;
    expect(pickDrop(rects, 2, g2, null), "账里没有 can.top ⇒ 落不到顶层").toBeNull();
    expect(pickDrop(rects, 2, { ...g2, top: true }, null)).toEqual({ is: "before", item: { machine: LOCAL, sid: "a" } });
  });

  it("组头右键 ＝ 同一份组的菜单", () => {
    head().dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 5, clientY: 5 }));
    expect(groupMenuItem(copyText("tabMenu.group.dissolve"))).toBeTruthy();
  });

  it("拖到收着的组头上 ⇒ 落点是进那一组排最后（`into`），组保持收着", () => {
    head().querySelector<HTMLElement>(".tab-group-caret")!.click();
    const rects = home(tm).bar.rows().map((r, i) => ({ ...r, top: r.tucked ? 0 : i * 30, height: r.tucked ? 0 : 30 }));
    const at = rects.find((r) => r.kind === "head")!;
    expect(pickDrop(rects, at.top + 15, { kind: "tabs", sids: ["y"] }, null)).toEqual({ is: "into", group: "g" });
    expect(collapsed()).toBe(true);
  });
});


// ==========================================================================
// 拖整个组 · 多选一起拖 · 拖的时候栏自己滚（假手势打真事件链）
// ==========================================================================
describe("拖整组 · 多选拖 · 自动滚", () => {
  let tm: TabManager;
  let bar: HTMLElement;
  let sent: ReturnType<typeof vi.spyOn>;
  const item = (sid: string) => ({ machine: LOCAL, sid });
  const flushBar = (): void => (tm as unknown as { refreshTabBar: () => void }).refreshTabBar();
  const rootOf = (sid: string): HTMLElement => home(tm).bar.tabButtons.get(sid)!.root;
  const headEl = (): HTMLElement => bar.querySelector<HTMLElement>(".tab-group-head")!;
  const rect = (el: HTMLElement, top: number, height: number): void => {
    el.getBoundingClientRect = (): DOMRect => ({ top, height, bottom: top + height, left: 0, right: 260, width: 260 }) as DOMRect;
  };
  const move = (y: number): void => {
    document.dispatchEvent(new MouseEvent("mousemove", { buttons: 1, clientX: 10, clientY: y, bubbles: true }));
  };
  const up = (y: number): void => {
    document.dispatchEvent(new MouseEvent("mouseup", { clientX: 10, clientY: y, bubbles: true }));
  };
  const down = (el: HTMLElement, y: number): void => {
    el.dispatchEvent(new MouseEvent("mousedown", { button: 0, buttons: 1, clientX: 10, clientY: y, bubbles: true }));
  };
  beforeEach(() => {
    vi.clearAllMocks();
    tm = makeTM();
    bar = document.body.firstElementChild as HTMLElement;
    home(tm).prefs.collectionsLoaded = true;
    for (const sid of ["x", "a", "b", "y", "z"]) tm.ensureTab(sid, `/w/${sid}`, "p", LOCAL);
    setGroups(tm, [{ id: "g", name: "订单", tabs: ["a", "b"] }]);
    sent = vi.spyOn(home(tm).prefs, "barMove").mockResolvedValue(null);
    flushBar();
    // 栏：x 0–30 · 组头 34–60 · a 60–90 · b 90–120 · y 126–156 · z 156–186
    rect(rootOf("x"), 0, 30);
    rect(headEl(), 34, 26);
    rect(rootOf("a"), 60, 30);
    rect(rootOf("b"), 90, 30);
    rect(rootOf("y"), 126, 30);
    rect(rootOf("z"), 156, 30);
  });
  afterEach(() => up(0));

  it("按住组头拖到最后 ⇒ 交「整组到 z 后面」那一句（组员次序 · 组由后端照它摆）；拖动不出［撤销］；松手那次 click 不收展", () => {
    down(headEl(), 40);
    move(50);
    expect(document.body.querySelector(".tab-drag-ghost")!.textContent).toBe(copyText("tabDrop.ghost.group", { name: "订单", n: 2 }));
    expect(bar.querySelector(".tab-group")!.classList.contains("dragging"), "整个组变暗").toBe(true);
    move(180); // z 的下半 ⇒ z 后面
    up(180);
    expect(sent.mock.calls).toEqual([[{ is: "group", id: "g" }, { is: "after", item: item("z") }]]);
    expect(home(tm).store.orderedIds, "交完不先挪").toEqual(["x", "a", "b", "y", "z"]);
    expect(vi.mocked(undoToast)).not.toHaveBeenCalled();
    headEl().click();
    expect(bar.querySelector(".tab-group")!.classList.contains("is-collapsed"), "拖完那次 click 被吞掉").toBe(false);
  });

  it("拖组压在别的标签页中间停多久都不合并（不攒停留）", () => {
    vi.useFakeTimers();
    try {
      down(headEl(), 40);
      move(50);
      move(141); // y 的正中
      expect(document.body.querySelector(".tab-drag-ghost"), "前置：真在拖整组").not.toBeNull();
      vi.advanceTimersByTime(DWELL_MS * 3);
      expect(rootOf("y").classList.contains("drop-onto")).toBe(false);
      up(141);
      expect((sent.mock.calls.flat() as unknown[]).some((x) => (x as { is?: string }).is === "onto"), "不起新组 · 不合并").toBe(false);
    } finally {
      vi.useRealTimers();
    }
  });

  it("多选后拖其中一个 ⇒ 选中的一起交（照栏里的先后）、仍选着；影子写「+N」", () => {
    tm.switchTo("y");
    home(tm).bar["host"].pick("z", "toggle"); // 第一次 Ctrl 点把当前那个（y）带上
    down(rootOf("z"), 170);
    move(160);
    move(5); // x 的上 1/4 ⇒ x 前面
    expect(document.body.querySelector(".tab-drag-ghost")!.textContent).toContain(copyText("tabDrop.ghost.many", { title: "z", n: 1 }).slice(-2));
    up(5);
    expect(sent.mock.calls).toEqual([[{ is: "tabs", items: [item("y"), item("z")] }, { is: "before", item: item("x") }]]);
    const selected = ["x", "y", "z", "a", "b"].filter((s) => rootOf(s).classList.contains("selected"));
    expect(selected, "仍选着").toEqual(["y", "z"]);
    expect(bar.querySelectorAll(".tab.selected").length).toBe(2);
  });

  it("多选一起压在组员中间停住 ⇒ 交「落在 a 身上起新组」（套在订单里，后端起名）；不出［撤销］", async () => {
    vi.useFakeTimers();
    try {
      tm.switchTo("y");
      home(tm).bar["host"].pick("z", "toggle");
      down(rootOf("y"), 140);
      move(130);
      move(75); // a 的正中
      vi.advanceTimersByTime(DWELL_MS);
      up(75);
      expect(sent.mock.calls).toEqual([[{ is: "tabs", items: [item("y"), item("z")] }, { is: "onto", item: item("a") }]]);
      await vi.advanceTimersByTimeAsync(0);
      expect(vi.mocked(undoToast)).not.toHaveBeenCalled();
    } finally {
      vi.useRealTimers();
    }
  });

  it("拖到栏底边 24px 内 ⇒ 栏每帧往下滚（离边越近越快），离开那一段就停", () => {
    const list = bar.querySelector<HTMLElement>(".tab-list")!;
    rect(list, 0, 200);
    let top = 0;
    Object.defineProperty(list, "scrollTop", { configurable: true, get: () => top, set: (v: number) => (top = v) });
    const frames: FrameRequestCallback[] = [];
    const raf = vi.spyOn(globalThis, "requestAnimationFrame").mockImplementation((cb) => (frames.push(cb), frames.length));
    try {
      down(rootOf("x"), 10);
      move(100); // 中间：不滚
      expect(frames.length, "中间那一段不排帧").toBe(0);
      move(198); // 离栏底 2px
      expect(frames.length, "排上了一帧").toBe(1);
      frames.shift()!(0);
      expect(top, "贴边那一段一帧滚 11px").toBe(11);
      expect(frames.length, "还在那一段 ⇒ 接着排下一帧").toBe(1);
      move(100); // 回到中间
      frames.shift()!(0);
      expect(top, "离开那一段 ⇒ 不再滚").toBe(11);
    } finally {
      raf.mockRestore();
    }
  });
});


// ==========================================================================
// 键盘（焦点在栏里）· 右键「分组 ▸」· 命令（分组第四批）
// ==========================================================================
describe("栏里的键盘 · 右键「分组 ▸」", () => {
  let tm: TabManager;
  let bar: HTMLElement;
  const flushBar = (): void => (tm as unknown as { refreshTabBar: () => void }).refreshTabBar();
  const rootOf = (sid: string): HTMLElement => home(tm).bar.tabButtons.get(sid)!.root;
  const headEl = (): HTMLElement => bar.querySelector<HTMLElement>(".tab-group-head")!;
  const press = (key: string, init: KeyboardEventInit = {}): void => {
    (document.activeElement as HTMLElement).dispatchEvent(new KeyboardEvent("keydown", { key, code: key, bubbles: true, cancelable: true, ...init }));
  };
  const focused = (): string => {
    const r = home(tm).bar.focusedRow();
    return r === null ? "-" : r.kind === "tab" ? r.sid : `H:${r.gid}`;
  };
  const toasts = (): string[] => vi.mocked(undoToast).mock.calls.map((c) => String(c[0]));
  const menuLabels = (): string[] =>
    [...document.body.querySelectorAll<HTMLElement>("[role=menu] [role^=menuitem]")].map((b) => b.querySelector("[data-part=label]")?.textContent ?? b.textContent ?? "");
  const closeMenus = (): void => document.body.querySelectorAll("[role=menu]").forEach((n) => n.remove());
  beforeEach(() => {
    vi.clearAllMocks();
    tm = makeTM();
    bar = document.body.firstElementChild as HTMLElement;
    home(tm).prefs.collectionsLoaded = true;
    for (const sid of ["x", "a", "b", "y", "z"]) tm.ensureTab(sid, `/w/${sid}`, "p", LOCAL);
    setGroups(tm, [{ id: "g", name: "订单", tabs: ["a", "b"] }]);
    flushBar();
  });
  afterEach(closeMenus);

  it("↑↓ 走行：组头也是一行；收着的组只走组头", () => {
    rootOf("x").focus();
    const walk: string[] = [focused()];
    for (let i = 0; i < 5; i++) {
      press("ArrowDown");
      walk.push(focused());
    }
    expect(walk).toEqual(["x", "H:g", "a", "b", "y", "z"]);
    press("ArrowUp");
    expect(focused()).toBe("y");
    home(tm).prefs.collections[0].collapsed = true;
    flushBar();
    rootOf("x").focus();
    press("ArrowDown");
    press("ArrowDown");
    expect(focused(), "收着的组员跳过").toBe("y");
  });

  it("Enter：标签页切过去；组头收起 / 展开。← 组员上跳到组头、组头上收起；→ 展开", () => {
    rootOf("y").focus();
    press("Enter");
    expect(tm.activeSessionId()).toBe("y");
    rootOf("b").focus();
    press("ArrowLeft");
    expect(focused()).toBe("H:g");
    press("ArrowLeft");
    expect(home(tm).prefs.collections[0].collapsed).toBe(true);
    expect(focused(), "收起之后焦点还在组头").toBe("H:g");
    press("ArrowRight");
    expect(home(tm).prefs.collections[0].collapsed ?? false).toBe(false);
    press("Enter");
    expect(home(tm).prefs.collections[0].collapsed).toBe(true);
  });

  it("Space：选中 / 取消（同 Ctrl 点），不切过去", () => {
    tm.switchTo("x");
    rootOf("z").focus();
    press(" ");
    expect(tm.activeSessionId()).toBe("x");
    expect(rootOf("z").classList.contains("selected")).toBe(true);
  });

  it("Alt+↓ / Alt+↑：挪一格，跨过组边界就进 / 出组（只交那一句，后端照它摆）；不出［撤销］", async () => {
    const sent = vi.spyOn(home(tm).prefs, "barMove").mockResolvedValue(null);
    const it_ = (sid: string) => ({ machine: LOCAL, sid });
    rootOf("x").focus();
    tm.moveFocused(1);
    rootOf("a").focus();
    tm.moveFocused(-1);
    rootOf("b").focus();
    tm.moveFocused(1);
    rootOf("z").focus();
    tm.moveFocused(-1);
    expect(sent.mock.calls).toEqual([
      [{ is: "tabs", items: [it_("x")] }, { is: "before", item: it_("a") }], // 从组上面往下碰到组头 ⇒ 进组排第一
      [{ is: "tabs", items: [it_("a")] }, { is: "after", item: it_("x") }], // 组里第一个再往上 ⇒ 出组、放到组前面
      [{ is: "tabs", items: [it_("b")] }, { is: "before", item: it_("y") }], // 组里最后一个再往下 ⇒ 出组、放到组后面
      [{ is: "tabs", items: [it_("z")] }, { is: "before", item: it_("y") }], // 散的之间只排序
    ]);
    await settleGroups();
    expect(toasts()).toEqual([]);
  });

  it("组头上 Alt+↓ ⇒ 整组挪一格（交「整组到 y 后面」）", () => {
    const sent = vi.spyOn(home(tm).prefs, "barMove").mockResolvedValue(null);
    headEl().focus();
    tm.moveFocused(1);
    expect(sent.mock.calls).toEqual([[{ is: "group", id: "g" }, { is: "after", item: { machine: LOCAL, sid: "y" } }]]);
    expect(focused()).toBe("H:g");
  });

  it("Alt+← 出组（放到组后面）；Alt+→ 与上一行成组（上一行在别的组里 ⇒ 进那一组排它后面；同一层的 ⇒ 落在它身上起新组）", () => {
    const sent = vi.spyOn(home(tm).prefs, "barMove").mockResolvedValue(null);
    const it_ = (sid: string) => ({ machine: LOCAL, sid });
    rootOf("a").focus();
    tm.leaveFocused();
    rootOf("y").focus();
    tm.joinPrevFocused();
    rootOf("z").focus();
    tm.joinPrevFocused();
    expect(sent.mock.calls).toEqual([
      [{ is: "tabs", items: [it_("a")] }, { is: "before", item: it_("y") }],
      [{ is: "tabs", items: [it_("y")] }, { is: "after", item: it_("b") }],
      [{ is: "tabs", items: [it_("z")] }, { is: "onto", item: it_("y") }],
    ]);
  });

  it("F2 改焦点那一行：组头上 ⇒ 组名；组员 · 散的标签页上 ⇒ 这个标签页的名（不是它所在组的名）", () => {
    headEl().focus();
    tm.renameFocused();
    expect(document.activeElement?.tagName).toBe("INPUT");
    expect((document.activeElement as HTMLInputElement).value).toBe("订单");
    press("Escape");
    expect(focused(), "Esc 收框 ⇒ 焦点回组头").toBe("H:g");
    for (const sid of ["b", "y"]) {
      rootOf(sid).focus();
      tm.renameFocused();
      const box = document.activeElement as HTMLInputElement;
      expect(box.tagName, `${sid} 上开了框`).toBe("INPUT");
      expect(box.value, `${sid} 上改的是标签页名`).toBe(home(tm).store.tabs.get(sid)!.label ?? "");
      expect(box.placeholder).toBe(copyText("history.rename.prompt"));
      box.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", bubbles: true, cancelable: true }));
    }
  });

  it("Shift+F10 / 菜单键：开焦点那一行的菜单（组头 ⇒ 组的菜单）；焦点不在栏里 ⇒ 照旧当前标签页", () => {
    tm.switchTo("x");
    headEl().focus();
    tm.openActiveMenu();
    expect(menuLabels()).toContain(copyText("tabMenu.group.dissolve"));
    closeMenus();
    rootOf("y").getClientRects = () => [new DOMRect(0, 0, 10, 10)] as unknown as DOMRectList;
    rootOf("y").focus();
    tm.openActiveMenu();
    expect(menuLabels()).toContain(copyText("tabMenu.collection.add"));
    expect(menuLabels()).not.toContain(copyText("tabMenu.group.dissolve"));
  });

  it("F6：栏 ↔ 主区轮", () => {
    tm.switchTo("y");
    (document.activeElement as HTMLElement | null)?.blur();
    tm.cycleFocus();
    expect(focused(), "进栏落在当前标签页上").toBe("y");
    tm.cycleFocus();
    expect(home(tm).bar.focusedRow(), "回主区").toBeNull();
  });

  it("右键「分组 ▸」：新建分组 · 各组（所在的打勾）· 移出分组（不在组里灰）；顶层没有单独的「移出分组「x」」", () => {
    rootOf("a").dispatchEvent(new MouseEvent("contextmenu", { bubbles: true }));
    const labels = menuLabels();
    expect(labels).toContain(copyText("tabMenu.collection.add"));
    expect(labels.filter((l) => l === copyText("tabMenu.collection.remove")), "只在子菜单里出一次").toHaveLength(1);
    const items = [...document.body.querySelectorAll<HTMLElement>("[role=menu] [role^=menuitem]")];
    const of = (l: string): HTMLElement => items.find((b) => (b.querySelector("[data-part=label]")?.textContent ?? b.textContent) === l)!;
    expect(of("订单").getAttribute("aria-checked") ?? of("订单").getAttribute("role"), "所在的打勾").toMatch(/true|checkbox|radio/);
    closeMenus();
    rootOf("y").dispatchEvent(new MouseEvent("contextmenu", { bubbles: true }));
    const leave = [...document.body.querySelectorAll<HTMLElement>("[role=menu] [role^=menuitem]")].find(
      (b) => (b.querySelector("[data-part=label]")?.textContent ?? "") === copyText("tabMenu.collection.remove"),
    )!;
    expect(leave.getAttribute("aria-disabled") === "true" || (leave as HTMLButtonElement).disabled, "散的 ⇒ 移出分组灰着").toBe(true);
  });

  it("右键「新建分组」：不弹框，交组的账建一组把它放进去（名字后端定之前暂用项目名 · 「分组 N」）", async () => {
    const found = vi.spyOn(home(tm).prefs, "foundOne").mockResolvedValue(null);
    rootOf("y").dispatchEvent(new MouseEvent("contextmenu", { bubbles: true }));
    groupMenuItem(copyText("tabMenu.collection.new")).click();
    expect(document.body.querySelector('[aria-modal="true"]'), "不弹对话框").toBeNull();
    expect(found.mock.calls).toEqual([["y"]]);
    await settleGroups();
    expect(toasts()).toEqual([]);
  });

  it("右键点别的组 ⇒ 交「进那一组排最后」；不出［撤销］", async () => {
    const sent = vi.spyOn(home(tm).prefs, "barMove").mockResolvedValue(null);
    rootOf("y").dispatchEvent(new MouseEvent("contextmenu", { bubbles: true }));
    groupMenuItem("订单").click();
    expect(sent.mock.calls).toEqual([[{ is: "tabs", items: [{ machine: LOCAL, sid: "y" }] }, { is: "into", group: "g" }]]);
    await settleGroups();
    expect(toasts()).toEqual([]);
  });

  it("命令面板三条：列不列看组数与作用对象；新建 / 移出作用于当前（选了几个 ⇒ 选中的）；加入分组…开「分组 ▸」那一层", async () => {
    const found = vi.spyOn(home(tm).prefs, "foundOne").mockResolvedValue(null);
    const sent = vi.spyOn(home(tm).prefs, "barMove").mockResolvedValue(null);
    tm.switchTo("y");
    expect(tm.groupCommandState(), "一个组、当前散着").toEqual({ groups: 1, grouped: 0 });
    tm.foundGroupFromCommand();
    expect(found.mock.calls).toEqual([["y"]]);
    tm.leaveGroupFromCommand();
    expect(sent, "散着的不交移出").not.toHaveBeenCalled();
    // 选了几个 ⇒ 作用于选中的（在组里的那几个）。
    tm.switchTo("a");
    for (const sid of ["a", "z"]) rootOf(sid).dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, ctrlKey: true }));
    expect(tm.groupCommandState()).toEqual({ groups: 1, grouped: 1 });
    tm.leaveGroupFromCommand();
    expect(sent.mock.calls).toEqual([[{ is: "tabs", items: [{ machine: LOCAL, sid: "a" }] }, { is: "before", item: { machine: LOCAL, sid: "y" } }]]);
    rootOf("a").getClientRects = () => [new DOMRect(0, 0, 10, 10)] as unknown as DOMRectList;
    tm.openGroupMenuFromCommand();
    expect(menuLabels()).toContain(copyText("tabBatch.menu.found", { n: 2 }));
    expect(menuLabels()).toContain(copyText("tabBatch.menu.joinOne", { name: "订单", n: 1 }));
  });
});


// ==========================================================================
// 组画成一块。块边说「在组里」，拖的时候「进组」点亮的是那一块、
// 插入线画在块里面；组外的线画在块外。窄栏组员的悬停卡首行带组名（I8）。
// ==========================================================================
describe("ui3 · 组成块：落点反馈看块、窄栏悬停带组名", () => {
  let tm: TabManager;
  const parts = (gid: string): { wrap: HTMLElement; head: HTMLElement; list: HTMLElement } => home(tm).bar.groupParts(gid)!;
  const rect = (el: HTMLElement, left: number, right: number, top = 0, height = 0): void => {
    el.getBoundingClientRect = (): DOMRect => ({ left, right, top, height, bottom: top + height, width: right - left }) as DOMRect;
  };
  const mark = (t: BarTo | null): void => (home(tm).dragger as unknown as { mark(t: BarTo | null): void }).mark(t);
  const line = (): HTMLElement => document.body.querySelector<HTMLElement>(`.${tg.dropLine}`)!;
  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    tm = makeTM();
    home(tm).prefs.collectionsLoaded = true;
    tm.ensureTab("a", "/c1", "p", LOCAL);
    tm.ensureTab("b", "/c2", "p", LOCAL);
    tm.ensureTab("c", "/c3", "p", LOCAL);
    setGroups(tm, [{ id: "g1", name: "订单", tabs: ["b", "c"] }]);
    (tm as unknown as { refreshTabBar: () => void }).refreshTabBar();
    rect(home(tm).bar.listEl, 0, 260, 0, 400);
    rect(parts("g1").wrap, 6, 254);
    // 起拖（a），线才建出来。
    home(tm).bar.tabButtons.get("a")!.root.dispatchEvent(new MouseEvent("mousedown", { button: 0, buttons: 1, clientX: 0, clientY: 5, bubbles: true }));
    document.dispatchEvent(new MouseEvent("mousemove", { buttons: 1, clientX: 0, clientY: 40, bubbles: true }));
  });
  afterEach(() => {
    document.dispatchEvent(new MouseEvent("mouseup", { bubbles: true }));
    document.body.querySelectorAll(".tab-drag-ghost").forEach((n) => n.remove());
    delete document.body.dataset.tabBar;
  });

  it("落在组里 ⇒ 点亮的是整块（不是组员那一列）；线画在块里面", () => {
    mark(before("c"));
    expect(parts("g1").wrap.classList.contains(tg.hot), "进组要看得出：块边变 accent").toBe(true);
    expect(parts("g1").list.classList.contains(tg.hot), "引导线那一套撤了：组员那一列不再挂 hot").toBe(false);
    expect(line().hidden).toBe(false);
    expect(line().style.left, "线从块的左内边起（块左 6 ＋ 线内缩 6），不再按缩进 12 算").toBe("12px");
    expect(line().style.width, "线止于块的右内边").toBe(`${254 - 6 - 12}px`);
  });

  it("落在组外 ⇒ 哪块都不亮，线通栏", () => {
    mark(before("a"));
    expect(parts("g1").wrap.classList.contains(tg.hot)).toBe(false);
    expect(line().style.left).toBe("6px");
    expect(line().style.width).toBe(`${260 - 6 - 6}px`);
  });

  it("压在组员中间停住（在这一组里起新组）· 落在组头（进组）⇒ 块亮；压在散的上（建组）⇒ 不亮", () => {
    mark({ is: "onto", item: { machine: LOCAL, sid: "b" } });
    expect(parts("g1").wrap.classList.contains(tg.hot), "压住组员 ＝ 新组套在这一组里").toBe(true);
    mark({ is: "into", group: "g1" });
    expect(parts("g1").wrap.classList.contains(tg.hot), "落在组头 ＝ 进这一组").toBe(true);
    mark({ is: "onto", item: { machine: LOCAL, sid: "a" } });
    expect(parts("g1").wrap.classList.contains(tg.hot), "建新组不点亮别的块").toBe(false);
    mark(null);
    expect(parts("g1").wrap.classList.contains(tg.hot), "收尾清干净").toBe(false);
  });

  it("当前标签页在收着的组里 ⇒ 块边升一档（块上挂 has-current）；展开着不挂", () => {
    document.dispatchEvent(new MouseEvent("mouseup", { bubbles: true })); // 先收掉 beforeEach 起的拖（拖拽中整刷挂起）
    tm.switchTo("b");
    const caret = (): HTMLElement => parts("g1").head.querySelector<HTMLElement>(".tab-group-caret")!;
    caret().click();
    expect(parts("g1").wrap.classList.contains("is-collapsed"), "前提：收起来了").toBe(true);
    expect(parts("g1").wrap.classList.contains("has-current")).toBe(true);
    caret().click();
    expect(parts("g1").wrap.classList.contains("has-current"), "展开着：当前行自己有 accent，块边不变色").toBe(false);
  });

  it("窄栏：组员悬停卡首行「组名 · 标题」；散的照旧；宽栏照旧", () => {
    const title = (sid: string): string => cardOf(tm, sid)!.querySelector(".tab-hover-title")!.textContent!;
    const plain = title("b");
    document.body.dataset.tabBar = "folded";
    expect(title("b")).toBe(copyText("tabBar.group.memberHint", { group: "订单", title: plain }));
    expect(title("b").startsWith("订单 · ")).toBe(true);
    expect(title("a"), "散的不带组名").toBe(home(tm).store.tabs.get("a")!.title);
    delete document.body.dataset.tabBar;
    expect(title("b"), "宽栏看得见组，不重复").toBe(plain);
  });

  it("块的样子：`--group-fill` 是 3% 白；组是淡底 ＋ 细边 ＋ 圆角 8，组员不缩进、没有引导线", () => {
    const tokens = readFileSync(resolve(REPO_ROOT, "src/shared/theme/tokens.css"), "utf8");
    expect(tokens).toMatch(/--group-fill:\s*#ffffff08;/);
    const css = readFileSync(resolve(REPO_ROOT, "src/frontend/ui/styles.css"), "utf8");
    const rule = (sel: string): string => {
      const m = new RegExp(`\\n${sel.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")} \\{([^}]*)\\}`).exec(css);
      expect(m, `styles.css 里没有 ${sel} 这一条`).not.toBeNull();
      return m![1];
    };
    const group = rule(".tab-group");
    expect(group).toMatch(/background:\s*var\(--group-fill\)/);
    expect(group).toMatch(/border:\s*1px solid var\(--border-soft\)/);
    expect(group).toMatch(/border-radius:\s*var\(--radius-l\)/);
    const list = rule(".tab-group-list");
    expect(list, "组员不另缩进").not.toMatch(/margin-left/);
    expect(list, "引导线去掉").not.toMatch(/border-left/);
  });
});
