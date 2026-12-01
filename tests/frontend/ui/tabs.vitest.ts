// Tab 生命周期状态机的 DOM 单元测试（vitest + jsdom）。
//
// 为什么需要它：那次迭代两个真 bug 都在 tabs.ts 的生命周期里——
//   1) resume 后已结束的 Tab 不回到活（今天活不活只由那台的脸说，`onFace`）；
//   2) 关 Tab 只允许已结束的（closeTab 守卫，照脸上的 `can.close`）。
// tabs.ts 重度依赖 DOM + 一堆协作模块（MessageStream / RecordTimeline / BranchFolder /
// 渲染 / Tauri IPC），无法像现有 *.test.ts 那样在裸 node 里测。这里用 jsdom 提供真 DOM、
// 把重协作者 mock 成空壳，于是能在真 TabManager 实例上断言状态翻转。
// 这一份只留「拉窗」那几组（↗ 只发壳一条命令 · 拉前 · 行尾 ↗）与握手说做不到的置灰 · 栏顶右键；别的组按模块拆在 `tabs-*.vitest.ts` · `tab-bar-*.vitest.ts` · `tab-groups-backend.vitest.ts`。
// 替身与夹具住 `tabs-rig-mocks.ts` · `tabs-rig.ts`（几份共用）。

import { describe, it, expect, vi, beforeEach, afterEach, onTestFinished } from "vitest";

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
import { updateBackendOf } from "../../../src/frontend/ui/features/machines/backend-deploy";
import { type ChanCallArgs } from "../../test-support/chan-fake";
import { failToast, noteMessage, toast as showActionFailureToast, type ToastOptions } from "../../../src/frontend/ui/kit/toast";
import { __setHostFactsForTests } from "../../../src/frontend/ui/features/machines/settings/host-os";
import { TabManager } from "../../../src/frontend/ui/features/sessions/tabs";
import { goldenFace, liveFace } from "../../test-support/session-faces";
import { closeMenu } from "../../../src/frontend/ui/kit/menu";
import { TabBarHead } from "../../../src/frontend/ui/features/sessions/tab-bar-head";
import { DEFAULT_HEAD, HEAD_ENTRIES, type HeadId } from "../../../src/frontend/ui/global-dests";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { factsOn } from "../../test-support/host-facts";
import { home, makeTM } from "./tabs-rig";


/**
 * ★★ ↗：点那一下只发壳一条命令（`bring_terminal_to_front {origin, sid}`）：问本机后端会话在这台电脑上的哪儿、找窗口、拉前都在壳里，
 * 回切过去了或本机后端写好的那一张（壳照结局码挑）；本机会话与远端会话同一条路、同一个形。
 * 前端不问后端、不排先后、不按结局挑字：交来的那一张照摆（句子逐种判在 `tests/common/face-core/front_tests.rs`）。
 * 切过去了什么都不出；壳拒了（问本机后端没问成）⇒ 照壳交来的那一句进失败提示。
 */
describe("：↗ 只发壳一条命令", () => {
  const mockInvoke = invoke as unknown as ReturnType<typeof vi.fn>;
  /** 一张写好的浮层（字是夹具里的占位，判的是照摆）。 */
  const face = (title: string, body: string, tone: "plain" | "warn" | "fail", acts: unknown[] = [], hint?: string) => ({ title, body, tone, acts, ...(hint ? { hint } : {}) });
  const said = (f: ReturnType<typeof face>) => ({ kind: "said", ...f });
  /** 壳那一条命令回什么。 */
  function answer(front: () => Promise<unknown>): void {
    mockInvoke.mockImplementation((cmd: string) => (cmd === "bring_terminal_to_front" ? front() : Promise.resolve([])));
  }
  const shellCalls = (): unknown[] => (mockInvoke.mock.calls as [string, unknown][]).filter(([c]) => c === "bring_terminal_to_front").map(([, a]) => a);
  beforeEach(() => {
    vi.clearAllMocks();
    mockInvoke.mockReset();
    __setHostFactsForTests(factsOn("windows"));
    document.querySelectorAll("[data-role=front-result]").forEach((e) => e.closest("[role=dialog]")?.remove());
  });
  afterEach(() => __setHostFactsForTests(null));

  /** 拉窗那一下（会话头 · 命令面板 · 快捷键同一条路，`frontFor`）。每一下之前清掉底部条的记账：量的只是这一下出了什么。 */
  async function clickFront(tm: TabManager, sid: string): Promise<void> {
    vi.mocked(showActionFailureToast).mockClear();
    tm.frontFor(sid);
    for (let i = 0; i < 8; i++) await new Promise((r) => setTimeout(r, 0));
  }
  /** 这一下出的那一条底部条（结局只有这一种样子）；没出 ⇒ `null`。 */
  const pop = (): { title: string; detail: string; opts: ToastOptions } | null => {
    const c = vi.mocked(showActionFailureToast).mock.calls.at(-1);
    return c ? { title: c[0], detail: c[1], opts: c[2] ?? {} } : null;
  };
  const popText = (): string => (pop() ? `${pop()!.title}\n${pop()!.detail}` : "");
  /** 那一条上的按钮：修法在前，带复制详情的末尾一颗［复制详情］（底部条自己那一颗）。 */
  const popButtons = (): string[] => {
    const p = pop();
    if (!p) return [];
    const acts = p.opts.action === undefined ? [] : Array.isArray(p.opts.action) ? p.opts.action : [p.opts.action];
    return [...acts.map((a) => a.label), ...(p.opts.detail ? [copyText("detail.act.copy")] : [])];
  };
  const press = async (label: string): Promise<void> => {
    const p = pop()!;
    const acts = Array.isArray(p.opts.action) ? p.opts.action : p.opts.action ? [p.opts.action] : [];
    acts.find((a) => a.label === label)!.run();
    for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0));
  };

  it("★★ 本机会话与远端会话：各发壳一条 `bring_terminal_to_front {origin, sid}`；不问 session-window、别的一概不发", async () => {
    // 时钟接过来：建标签页那几下排下的定时器（停住才要的那一趟 · 后台冷读的空闲兜底）由判据放，不跟机器忙不忙赛跑。
    vi.useFakeTimers();
    onTestFinished(() => void vi.useRealTimers());
    const tm = makeTM();
    tm.ensureTab("l1", "/w", "p", LOCAL);
    tm.createSkeletonTab("r1", "/p", "devbox", false);
    for (const [sid, origin] of [
      ["l1", LOCAL],
      ["r1", "devbox"],
    ] as const) {
      // 建标签页那几下排下的读（骨架 · 会话事实 · 停住才要的那一趟 · 后台冷读）先全放完、落完：量的只是拉窗那一下发了什么。
      answer(() => Promise.resolve({ kind: "switched" }));
      await vi.runAllTimersAsync();
      mockInvoke.mockReset();
      answer(() => Promise.resolve({ kind: "switched" }));
      vi.mocked(showActionFailureToast).mockClear();
      tm.frontFor(sid);
      // 拉窗那一下排下的也放完再判（它若排了读，这里就量得到）。
      await vi.runAllTimersAsync();
      expect(shellCalls(), sid).toEqual([{ origin, sid }]);
      const others = (mockInvoke.mock.calls as [string, unknown][]).filter(([c]) => c !== "bring_terminal_to_front");
      expect(others.map(([c, a]) => (c === "chan_call" ? `chan_call:${(a as ChanCallArgs).op}` : c)), `${sid}：拉窗只该有那一条壳命令`).toEqual([]);
      expect(pop(), `${sid}：切过去了，什么都不出`).toBeNull();
    }
  });

  it("★★ 壳交来的那一张照摆成底部一条（分不清：照实说拉不了、带灰字办法）；没有锚在按钮上的浮层", async () => {
    answer(() => Promise.resolve(said(face("后端写的标题", "后端写的正文", "warn", [], "后端写的灰字"))));
    const tm = makeTM();
    tm.createSkeletonTab("r1", "/p", "devbox", false);
    await clickFront(tm, "r1");
    expect(pop()?.title).toBe("后端写的标题");
    expect(pop()?.opts.level).toBe("warn");
    expect(popText()).toContain("后端写的正文");
    expect(popText()).toContain("后端写的灰字");
    expect(popButtons(), "那一张没带按钮 ⇒ 不出").toEqual([]);
    expect(document.querySelector("[data-role=front-result]"), "不另起浮层").toBeNull();
  });

  it("★ 那一张的语气与按钮照摆", async () => {
    const cases: [unknown, string, string, string[], string][] = [
      [face("甲", "甲正文", "plain", [{ kind: "open-in-terminal" }]), "甲", "甲正文", [copyText("mobDrawer.item.terminal")], "info"],
      [face("乙", "乙正文", "plain"), "乙", "乙正文", [], "info"],
      [face("丙", "", "fail", [{ kind: "retry" }, { kind: "copy", detail: "d" }]), "丙", "", [copyText("front.act.retry"), copyText("detail.act.copy")], "error"],
      [face("丁", "丁正文", "warn", [{ kind: "update" }]), "丁", "丁正文", [copyText("front.act.update")], "warn"],
    ];
    const tm = makeTM();
    tm.createSkeletonTab("r1", "/p", "devbox", false);
    for (const [f, title, body, buttons, level] of cases) {
      mockInvoke.mockReset();
      answer(() => Promise.resolve(said(f as ReturnType<typeof face>)));
      await clickFront(tm, "r1");
      expect(pop()?.title, title).toBe(title);
      if (body) expect(popText(), title).toContain(body);
      expect(popButtons(), title).toEqual(buttons);
      expect(pop()?.opts.level, title).toBe(level);
    }
  });

  it("★ 壳拒了（问本机后端没问成）⇒ 不出空的一条、接住：照壳交来的那一句进失败提示（详情可复制）", async () => {
    const tm = makeTM();
    tm.createSkeletonTab("r8", "/p", "devbox", false);
    const refused = Object.assign(new Error("壳拒的那一句"), { detail: "壳的详情" });
    answer(() => Promise.reject(refused));
    vi.mocked(failToast).mockClear();
    await clickFront(tm, "r8");
    expect(vi.mocked(failToast).mock.calls, "失败提示的标题是那一下的说法「切到终端」").toEqual([[copyText("terminal.head.front"), refused]]);
    expect(pop(), "拿不到那一张就不出空的一条").toBeNull();
  });

  it("★ 壳那一张带［在 cc-monitor 里打开］（Wayland 桌面上切不了）⇒ 点了交 main 开这个会话的终端页", async () => {
    answer(() => Promise.resolve(said(face("切不了", "Wayland", "plain", [{ kind: "open-here" }]))));
    const tm = makeTM();
    const opened: string[] = [];
    tm.onOpenHere = (sid) => opened.push(sid);
    tm.createSkeletonTab("r5", "/p", "devbox", false);
    await clickFront(tm, "r5");
    expect(pop()?.title).toBe("切不了");
    expect(popButtons()).toEqual([copyText("front.act.openHere")]);
    await press(copyText("front.act.openHere"));
    expect(opened).toEqual(["r5"]);
  });

  it("★ 切过去了：什么都不出（不打勾、不弹）", async () => {
    answer(() => Promise.resolve({ kind: "switched" }));
    const tm = makeTM();
    tm.createSkeletonTab("r2", "/p", "devbox", false);
    await clickFront(tm, "r2");
    expect(mockInvoke.mock.calls.map((c) => c[0]), "`attachable:false` 不在前端短路拉窗").toContain("bring_terminal_to_front");
    expect(pop(), "成功了还出了一条").toBeNull();
  });

  it("★ 在飞时同一个会话再点不重发", async () => {
    let done: (v: unknown) => void = () => {};
    answer(() => new Promise((r) => (done = r)));
    const tm = makeTM();
    tm.ensureTab("l1", "/w", "p", LOCAL);
    tm.frontFor("l1");
    tm.frontFor("l1");
    for (let i = 0; i < 8; i++) await new Promise((r) => setTimeout(r, 0));
    expect(shellCalls().length, "在飞时再点不重发").toBe(1);
    done({ kind: "switched" });
  });

  it("★ 分不清 ⇒ 候选列成菜单；挑了一个窗口就带着它再发一次 `bring_terminal_to_front {origin, sid, pick}`", async () => {
    const a = { title: "窗口甲", program: "终端甲", hwnd: 11, pid: 101, start: "1001" };
    const b = { title: "窗口乙", program: "终端乙", hwnd: 22, pid: 202, start: "1002" };
    let n = 0;
    answer(() => Promise.resolve(n++ === 0 ? { kind: "pick", face: face("分不清", "挑一个", "warn"), windows: [a, b] } : { kind: "switched" }));
    const tm = makeTM();
    tm.createSkeletonTab("r6", "/p", "devbox", false);
    onTestFinished(() => document.querySelectorAll('[role="menu"]').forEach((m) => m.remove()));
    await clickFront(tm, "r6");
    expect(shellCalls(), "第一下只带 origin · sid").toEqual([{ origin: "devbox", sid: "r6" }]);
    const items = [...document.querySelectorAll<HTMLElement>('[role="menu"] [role^="menuitem"]')];
    expect(["窗口甲", "窗口乙"].map((t) => items.some((i) => i.textContent?.includes(t))), "量具自检：两个候选都进了菜单").toEqual([true, true]);
    items.find((i) => i.textContent?.includes("窗口乙"))!.click();
    for (let i = 0; i < 8; i++) await new Promise((r) => setTimeout(r, 0));
    expect(shellCalls(), "挑的那一个原样带回壳").toEqual([
      { origin: "devbox", sid: "r6" },
      { origin: "devbox", sid: "r6", pick: b },
    ]);
    expect(pop(), "挑过去切到了：什么都不出").toBeNull();
  });

  it("★ ［更新］就地做：不开设置，经共用部署模块换上这一版；过程与结局各是一条底部条", async () => {
    const tm = makeTM();
    tm.createSkeletonTab("r5", "/p", "devbox", false);
    let finish: (v: string | null) => void = () => {};
    vi.mocked(updateBackendOf).mockImplementation((_o, _m, onStart) => {
      onStart?.();
      return new Promise((r) => (finish = r));
    });
    // 那台后端比这一版旧：本机后端写好的那一张带［更新］（壳原样交来）。
    const OLD = said(face("那台要更新", "", "warn", [{ kind: "update" }]));
    const clickUpdate = async (): Promise<void> => {
      mockInvoke.mockReset();
      mockInvoke.mockImplementation((cmd: string) => (cmd === "bring_terminal_to_front" ? Promise.resolve(OLD) : Promise.resolve([])));
      await clickFront(tm, "r5");
      expect(popButtons(), "量具自检：那一条上有［更新］").toContain(copyText("front.act.update"));
      await press(copyText("front.act.update"));
    };
    await clickUpdate();
    expect(vi.mocked(updateBackendOf).mock.calls.map((c) => [c[0], c[1]])).toEqual([["devbox", "devbox"]]);
    expect("onUpdateMachine" in tm, "［更新］还留着交给主窗口开设置窗的钩子").toBe(false);
    expect(pop()?.title, "在飞：说正在更新").toBe(copyText("front.title.updating", { machine: "devbox" }));
    expect(popButtons()).toEqual([]);
    finish("已部署 X");
    for (let i = 0; i < 4; i++) await new Promise((r) => setTimeout(r, 0));
    expect(pop()?.title).toBe(copyText("front.title.updated", { machine: "devbox" }));
    expect(popText()).toContain("已部署 X");
    expect(popButtons(), "换上了：不挂［重试］").toEqual([]);
    expect(popText(), "重拨成了：不叫人去重连").not.toContain(copyText("front.body.redialFailed"));
    expect(mockInvoke.mock.calls.filter((c) => c[0] === "backend_start").map((c) => c[1]), "换上了就重拨那台").toEqual([{ origin: "devbox" }]);

    // 换上了、重拨没成：才说要重连，给［重新连接］。
    vi.mocked(updateBackendOf).mockReset();
    vi.mocked(updateBackendOf).mockResolvedValue("已部署 Y");
    mockInvoke.mockReset();
    mockInvoke.mockImplementation((cmd: string) =>
      cmd === "bring_terminal_to_front" ? Promise.resolve(OLD) : cmd === "backend_start" ? Promise.reject(new Error("拨不通")) : Promise.resolve([]),
    );
    await clickFront(tm, "r5");
    await press(copyText("front.act.update"));
    expect(pop()?.title).toBe(copyText("front.title.updated", { machine: "devbox" }));
    expect(popText()).toContain(copyText("front.body.redialFailed"));
    expect(popButtons()).toEqual([copyText("history.list.reconnect")]);

    // 部署失败：红着说；壳带回的复制详情挂在［复制详情］上（复制的是那份详情，不是那一句）；［重试］再更新一次。
    vi.mocked(updateBackendOf).mockReset();
    vi.mocked(updateBackendOf).mockRejectedValue(Object.assign(new Error("上传失败"), { detail: "码：refused" }));
    await clickUpdate();
    expect(pop()?.title).toBe(copyText("front.title.updateFailed", { machine: "devbox" }));
    expect(pop()?.opts.level).toBe("error");
    expect(popText()).toContain("上传失败");
    expect(popButtons()).toEqual([copyText("front.act.retry"), copyText("detail.act.copy")]);
    expect(pop()?.opts.detail).toBe("码：refused");
    await press(copyText("front.act.retry"));
    expect(vi.mocked(updateBackendOf), "失败态的［重试］是再更新一次").toHaveBeenCalledTimes(2);

    // 会打断什么的确认框里点了取消：什么都不做、不再出一条。
    vi.mocked(updateBackendOf).mockReset();
    vi.mocked(updateBackendOf).mockResolvedValue(null);
    await clickUpdate();
    expect(popButtons(), "取消了：没有新的一条").toContain(copyText("front.act.update"));
  });

  it("★ 机器条那一行的［更新］与 ↗ 浮层 · 机器卡同一个动作（共用部署模块，先问会打断什么），不开设置窗", async () => {
    const tm = makeTM();
    vi.mocked(updateBackendOf).mockReset();
    vi.mocked(updateBackendOf).mockResolvedValue("已部署 Z");
    mockInvoke.mockReset();
    mockInvoke.mockResolvedValue([]);
    tm.fixMachine("devbox", "update");
    for (let i = 0; i < 4; i++) await new Promise((r) => setTimeout(r, 0));
    expect(vi.mocked(updateBackendOf).mock.calls.map((c) => [c[0], c[1]])).toEqual([["devbox", "devbox"]]);
    expect(mockInvoke.mock.calls.filter((c) => c[0] === "open_settings_window"), "不开设置窗").toEqual([]);
  });

  it("★ 机器条［更新］没换上 ⇒ 不弹红 toast（那一句由那台的状态成品写在机器条那一行，A2-17-14-2）", async () => {
    const tm = makeTM();
    vi.mocked(updateBackendOf).mockReset();
    vi.mocked(updateBackendOf).mockRejectedValue(new Error("推不上去-甲"));
    vi.mocked(failToast).mockClear();
    tm.fixMachine("devbox", "update");
    for (let i = 0; i < 4; i++) await new Promise((r) => setTimeout(r, 0));
    expect(vi.mocked(failToast)).not.toHaveBeenCalled();
  });

  it("★ ［重新连接］那台拒了（停用着 · 正在连 · 机器表里没有）⇒ 那一句原样进状态栏消息，不只进日志", async () => {
    const tm = makeTM();
    mockInvoke.mockReset();
    mockInvoke.mockImplementation((cmd: string) => (cmd === "backend_start" ? Promise.reject(new Error("那台停用着-甲")) : Promise.resolve([])));
    vi.mocked(noteMessage).mockClear();
    tm.fixMachine("devbox", "retry");
    for (let i = 0; i < 4; i++) await new Promise((r) => setTimeout(r, 0));
    expect(mockInvoke.mock.calls.filter((c) => c[0] === "backend_start").map((c) => c[1])).toEqual([{ origin: "devbox" }]);
    expect(vi.mocked(noteMessage).mock.calls.map((c) => c[0])).toEqual(["那台停用着-甲"]);
  });
});


describe("拉前 · 看它的终端：快捷键 · 命令面板各走各的那一格（本机远端同一道）", () => {
  const mockInvoke = invoke as unknown as ReturnType<typeof vi.fn>;
  beforeEach(() => {
    vi.clearAllMocks();
    mockInvoke.mockReset();
    mockInvoke.mockResolvedValue(undefined);
  });
  const frontSent = (): string[] =>
    (mockInvoke.mock.calls as [string, unknown][]).filter(([c]) => c === "bring_terminal_to_front").map(([c]) => c);
  const settle = async (): Promise<void> => {
    for (let i = 0; i < 4; i++) await new Promise((r) => setTimeout(r, 0));
  };

  it("★ 拉前做不了（那台写好的那一句）⇒ 那一句进状态栏消息、不弹 toast、**不发 IPC**", async () => {
    const tm = makeTM();
    tm.ensureTab("l1", "/w", "p", LOCAL);
    tm.onFace("l1", goldenFace("gone"));
    tm.switchTo("l1");
    tm.frontActive();
    await settle();
    expect(frontSent(), "做不了还发了拉窗的 IPC —— 那是装作试过").toEqual([]);
    expect(showActionFailureToast, "做不了不弹 toast").not.toHaveBeenCalled();
    const gone = goldenFace("gone").can.front;
    expect(noteMessage).toHaveBeenCalledWith(copyText("terminal.head.front"), gone.can === "no" ? gone.why : "量具自检：夹具该是不能");
  });

  it("★ 拉前：本机 · 远端 tmux 会话都走拉窗那一条（壳 `bring_terminal_to_front`），不开终端页", async () => {
    mockInvoke.mockImplementation((cmd: string) => Promise.resolve(cmd === "bring_terminal_to_front" ? { kind: "switched" } : undefined));
    const tm = makeTM();
    const opened: string[] = [];
    tm.onOpenHere = (sid) => opened.push(sid);
    for (const [sid, origin] of [["l1", LOCAL], ["r1", "devbox"]] as const) {
      mockInvoke.mockClear();
      tm.ensureTab(sid, "/w", "p", origin);
      tm.onFace(sid, liveFace("working", true));
      tm.switchTo(sid);
      tm.frontActive();
      await settle();
      expect(frontSent(), sid).toEqual(["bring_terminal_to_front"]);
    }
    expect(opened).toEqual([]);
  });

  it("★ 看它的终端：开底部抽屉的终端页、不发拉窗的 IPC；做不了 ⇒ 那一句进消息", async () => {
    const tm = makeTM();
    const opened: string[] = [];
    tm.onOpenHere = (sid) => opened.push(sid);
    tm.ensureTab("r1", "/p", "p", "devbox");
    tm.onFace("r1", liveFace("working", true));
    tm.switchTo("r1");
    tm.viewActive();
    await settle();
    expect(frontSent()).toEqual([]);
    expect(opened).toEqual(["r1"]);
    const bare = liveFace("working", false);
    tm.onFace("r1", bare);
    tm.viewActive();
    expect(opened).toEqual(["r1"]);
    expect(noteMessage).toHaveBeenCalledWith(copyText("sessionHead.act.terminal"), bare.can.view.can === "no" ? bare.can.view.why : "量具自检：夹具该是不能");
  });
});


describe("tab 行尾 ↗ 拉前（照 5.1.1）：一直在，做不了灰着、悬停说为什么", () => {
  const mockInvoke = invoke as unknown as ReturnType<typeof vi.fn>;
  beforeEach(() => {
    vi.clearAllMocks();
    mockInvoke.mockReset();
    mockInvoke.mockImplementation((cmd: string) => Promise.resolve(cmd === "bring_terminal_to_front" ? { kind: "switched" } : undefined));
  });
  const focusBtn = (tm: TabManager, sid: string): HTMLElement => home(tm).bar.tabButtons.get(sid)!.root.querySelector<HTMLElement>(".tab-focus")!;
  const sent = (): number => (mockInvoke.mock.calls as [string, unknown][]).filter(([c]) => c === "bring_terminal_to_front").length;

  it("★ 远端 tmux 会话：↗ 点得了，点了走拉窗那一条（不切 tab）", async () => {
    const tm = makeTM();
    tm.ensureTab("r1", "/p", "p", "devbox");
    tm.onFace("r1", liveFace("working", true));
    const b = focusBtn(tm, "r1");
    expect(b, "行尾有 ↗").not.toBeNull();
    expect(b.getAttribute("aria-disabled")).toBeNull();
    b.click();
    for (let i = 0; i < 4; i++) await new Promise((r) => setTimeout(r, 0));
    expect(sent()).toBe(1);
  });

  it("★ 已结束：↗ 灰着、data-why 是那台那一句；点了不发 IPC", async () => {
    const tm = makeTM();
    tm.ensureTab("l1", "/w", "p", LOCAL);
    const ended = goldenFace("ended");
    tm.onFace("l1", ended);
    await new Promise((r) => requestAnimationFrame(() => r(null))); // 推来的脸：栏排到帧末合批刷一次
    const b = focusBtn(tm, "l1");
    expect(b.getAttribute("aria-disabled")).toBe("true");
    expect(b.dataset.why).toBe(ended.can.front.can === "no" ? ended.can.front.why : "量具自检：夹具该是不能");
    b.click();
    for (let i = 0; i < 4; i++) await new Promise((r) => setTimeout(r, 0));
    expect(sent()).toBe(0);
  });
});


describe("那台握手时说过做不到的，菜单置灰并说为什么", () => {
  it("［结束］（`sessions-stop`）在「没有 tmux」的那台上不可点、字后面带原因；那台没说的项与没问过的机器照常", async () => {
    const { gateByOffer } = await import("../../../src/frontend/ui/features/sessions/tab-menu");
    const { chan } = await import("../../../src/comms/inward/chan");
    vi.mocked(invoke).mockImplementation(((cmd: string, args: { origin?: string }) =>
      Promise.resolve(
        cmd === "chan_offer" && args.origin === "net2-box"
          ? { ops: ["sessions-stop", "terminal-preview"], unavailable: [["sessions-stop", "no_tmux", "net2-box 无 tmux"]] }
          : null,
      )) as never);
    await chan.offer("net2-box");
    const click = vi.fn();
    const end = gateByOffer("net2-box", { id: "end", label: copyText("tabMenu.kill.label"), onClick: click });
    expect(end.enabled).toBe(false);
    expect(end.why, "第二行写为什么（不拼进项名）").toBe(copyText("control.unavailable.noTmux", { machine: "net2-box" }));
    expect(end.label).toBe(copyText("tabMenu.kill.label"));
    end.onClick?.();
    expect(click).not.toHaveBeenCalled();
    const preview = { id: "preview", label: "预览", onClick: click };
    expect(gateByOffer("net2-box", preview)).toBe(preview);
    const elsewhere = { id: "end", label: copyText("tabMenu.kill.label"), onClick: click };
    expect(gateByOffer("net2-other", elsewhere)).toBe(elsewhere);
    vi.mocked(invoke).mockResolvedValue(undefined);
  });
});


describe("栏顶右键 · 状态点读屏名", () => {
  afterEach(() => closeMenu());

  it("★ 栏顶任何一处右键（按钮之间的空白也算）⇒ 开编辑那一处、不露原生菜单", () => {
    const tm = makeTM();
    const edit = vi.fn();
    const run = Object.fromEntries(HEAD_ENTRIES.map((e) => [e.id, () => {}])) as unknown as Record<HeadId, (anchor: HTMLButtonElement) => void>;
    new TabBarHead({ run, chord: () => undefined, mount: (b, e) => tm.mountHeadActions(b, e), edit }).show(DEFAULT_HEAD);
    const head = document.querySelector<HTMLElement>(".tab-bar-head")!;
    for (const at of [head.querySelector<HTMLElement>(".tab-bar-head-sp")!, head, head.querySelector<HTMLElement>("[data-head]")!]) {
      const ev = new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 5, clientY: 5 });
      at.dispatchEvent(ev);
      expect(ev.defaultPrevented, at.className).toBe(true);
    }
    expect(edit).toHaveBeenCalledTimes(3);
  });

  it("★ 只变状态词（点不变：状态不明 → 空闲，同一颗空闲点）⇒ 点的读屏名跟着变", () => {
    const tm = makeTM();
    tm.ensureTab("s", "/w/s", "p", LOCAL);
    const tab = home(tm).store.tabs.get("s")!;
    const flush = (): void => (tm as unknown as { refreshTabBar: () => void }).refreshTabBar();
    const dot = (): HTMLElement => document.querySelector<HTMLElement>(".tab .tab-dot")!;
    const [unclear, idle] = [liveFace(null), liveFace("idle")];
    expect(unclear.dot, "两张脸同一颗点、只状态词不同").toBe(idle.dot);
    expect(unclear.name).not.toBe(idle.name);
    tab.face = unclear;
    flush();
    expect(dot().getAttribute("aria-label")).toBe(unclear.name);
    tab.face = idle;
    flush();
    expect(dot().getAttribute("aria-label")).toBe(idle.name);
  });
});
