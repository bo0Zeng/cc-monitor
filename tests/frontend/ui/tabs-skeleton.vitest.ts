// 标签页的判据（vitest + jsdom，真 TabManager）：骨架接入 · 容器与说不清 · 那台看不见了 · 没接骨架的 tab 按行号往下取 · 前端账本的上界。
// 替身与夹具住 `tabs-rig-mocks.ts` · `tabs-rig.ts`（几份标签页判据共用）。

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
import { launchRenderShim, sessionReadCalls, withHistoryReads, withSessionReads, recordReadCalls } from "../../test-support/chan-fake";
import { openSession } from "../../../src/frontend/ui/features/sessions/launch/session-open";
import { TabManager, type Tab } from "../../../src/frontend/ui/features/sessions/tabs";
import { goldenFace, liveFace } from "../../test-support/session-faces";
import { readFileSync } from "node:fs";
import { SkeletonLedger } from "../../../src/frontend/ui/features/sessions/record/live-window";
import { SkeletonView } from "../../../src/frontend/ui/features/sessions/record/skeleton-view";
import { resolve } from "node:path";
import { REPO_ROOT } from "../../test-support/repo-root.ts";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import { copyText } from "../../../src/frontend/ui/copy-table";
import { UNTIL_CEILING } from "../../test-support/wall-ceiling";
import { pinClock, home, groupBackend, makeTM, cardText } from "./tabs-rig";


// ═══════════════════════════════════════════════════════════════════════
// 〔骨架〕接入判据：索引 → 占位 → 门控 → 跳转。
// 本文件把 `MessageStream` / `RecordTimeline` mock 掉了 ⇒ 这里只判**接线**（要没要索引、
// 接没接上、哪些行收纳哪些建卡）；「只物化可见区」本身的几何判据住 `tests/frontend/ui/skeleton-view.vitest.ts`
// （那边是真 stream ＋ 真 timeline）。
// ═══════════════════════════════════════════════════════════════════════
describe("骨架接入：索引 → 占位 → 门控 → 跳转", () => {
  let tm: TabManager;
  beforeEach(() => {
    vi.clearAllMocks();
    tm = makeTM();
  });

  /** 第 s 行是哪一类记录（行与索引两边同一个算法）。 */
  const kindAt = (s: number): "said" | "reply" => (s % 3 === 0 ? "said" : "reply");
  const mk = (sid: string, seq: number, uuid: string) =>
    ({
      session_id: sid,
      cwd: "/p",
      path: `/p/${sid}.jsonl`,
      seq,
      record: { t: kindAt(seq), id: uuid } as never,
    }) as never;
  /** 索引：第 i 行的类是第 `i + shift` 行的（shift ≠ 0 模拟「seq 空间对不上」） */
  const idx = (n: number, shift = 0) => ({
    available: true,
    from: 0,
    end: n * 10,
    rows: Array.from({ length: n }, (_, i) => ({
      o: i * 10,
      n: 10,
      t: kindAt(i + shift),
      dr: "card",
      ch: 100,
      pl: 1,
    })),
  });
  // 骨架索引改走通道：一发 `chan_call` 译回「哪一问 ＋ 旧形参」（`chan-fake.ts::sessionReadCalls`）。
  const indexCalls = () =>
    sessionReadCalls(vi.mocked(invoke).mock.calls, "read_session_index").map((a) => ["read_session_index", a]);
  const settle = () => new Promise((r) => setTimeout(r, 0));

  /** 重放形状：尾巴先到（钉 floor=200），老的 [0,200) 后到 ⇒ 全收纳。`skip` 里的 seq 不发（模拟迟到）。 */
  function replay(sid: string, skip: Set<number> = new Set(), make: typeof mk = mk): Tab {
    tm.onLine(make(sid, 200, "u200")); // 首个 tab ⇒ active，非批期直渲钉 floor
    // jsdom 没布局 ⇒ `contentReachesBottom` 退回算术判据；给它一个「已满屏」的几何，
    // 否则批结束会把 [0,200) 全物化掉（那是没有骨架时的正确行为，不是本组要测的）
    const el = home(tm).store.tabs.get(sid)!.streamEl;
    Object.defineProperty(el, "scrollHeight", { value: 2000, configurable: true });
    Object.defineProperty(el, "clientHeight", { value: 800, configurable: true });
    tm.onBatchStart();
    for (let s = 201; s < 300; s++) tm.onLine(make(sid, s, `u${s}`));
    for (let s = 0; s < 200; s++) if (!skip.has(s)) tm.onLine(make(sid, s, `u${s}`));
    tm.onBatchEnd();
    return home(tm).store.tabs.get(sid)!;
  }

  it("批结束：active tab 要一次索引（本机 origin 逐字 `<local>`、从 0 起），到了就接骨架、哨兵退场", async () => {
    vi.mocked(invoke).mockImplementation(withHistoryReads(withSessionReads((cmd: string) =>
      Promise.resolve(cmd === "read_session_index" ? idx(300) : undefined),
    ) as never));
    const t = replay("sk");
    expect(indexCalls()).toEqual([
      ["read_session_index", { origin: "<local>", jsonlPath: "/p/sk.jsonl", fromOffset: 0 }],
    ]);
    await settle();
    expect(t.skeleton, "索引到了却没接上").not.toBeNull();
    expect(t.skeleton!.pendingRows).toBe(200);
    expect(t.stream.contentElement.querySelector(".stream-more-above")).toBeNull();
    const snap = JSON.parse(tm.debugSnapshot()) as { skeleton: { rows: number; pendingRows: number } };
    expect(snap.skeleton).toMatchObject({ rows: 300, pendingRows: 200 });
    // 只要一次：再结束一批、切走再切回都不重拉
    tm.onBatchStart();
    tm.onBatchEnd();
    expect(indexCalls().length).toBe(1);
  });

  // 切换可打断：索引是切进来那一下要的，回来时人已经切走了 ⇒ 不在后台接（接骨架要插占位、量几何、补可见区 ——
  // 收起的 tab 里做这些是白干还逼排版，快速连切时一串旧切换的活全堆在后面）。停着，切回来的下一帧再接。
  // 「停住」就是 `TabStreamView.STAY_MS`（150ms）这段时长 ⇒ 假时钟拨到界上两侧，不真等（数照写字面量，常量被改了要红）。
  it("★ 索引回来时 tab 已经切走 ⇒ 不在后台接；切回来停住了再接，不重问", async () => {
    vi.useFakeTimers();
    try {
      vi.mocked(invoke).mockImplementation(withHistoryReads(withSessionReads((cmd: string) =>
        Promise.resolve(cmd === "read_session_index" ? idx(300) : undefined),
      ) as never));
      const t = replay("pk"); // pk 是当前的，批结束要了索引（还没回来）
      tm.onLine(mk("pkOther", 5, "po5"));
      tm.switchTo("pkOther"); // 索引回来之前切走
      await vi.advanceTimersByTimeAsync(0);
      expect(t.skeleton, "切走了还在后台接骨架 ⇒ 旧切换的活还在干").toBeNull();
      tm.switchTo("pk");
      expect(t.skeleton, "同步段里不接（接要量几何）").toBeNull();
      await vi.advanceTimersByTimeAsync(149);
      expect(t.skeleton, "还没停够就接了").toBeNull();
      await vi.advanceTimersByTimeAsync(1);
      expect(t.skeleton, "切回来停住了该接上").not.toBeNull();
      expect(t.skeleton!.pendingRows).toBe(200);
      expect(indexCalls().filter(([, a]) => (a as { jsonlPath: string }).jsonlPath === "/p/pk.jsonl").length, "停着的那一份直接用，不重问").toBe(1);
    } finally {
      vi.useRealTimers();
    }
  });

  // 按住「下一个 tab」连切：每个 tab 只在眼前几十毫秒。要骨架索引（后端整份读那个会话的记录文件）、接骨架、刷大纲
  // 都是给「停下来看」的人准备的 —— 路过的 tab 一概不发、不接；在眼前停住了才做。
  it("★ 路过的 tab（切进来又马上切走）不要骨架索引；停住了才要", async () => {
    vi.useFakeTimers();
    try {
      vi.mocked(invoke).mockImplementation(withHistoryReads(withSessionReads((cmd: string) =>
        Promise.resolve(cmd === "read_session_index" ? idx(300) : undefined),
      ) as never));
      tm.onLine(mk("dwA", 1, "dwa1")); // 首个 tab ⇒ 当前
      tm.onLine(mk("dwB", 200, "u200")); // 后台 tab：直渲、钉 floor，还没要过索引
      const ofB = () => indexCalls().filter(([, a]) => (a as { jsonlPath: string }).jsonlPath === "/p/dwB.jsonl").length;
      tm.switchTo("dwB");
      tm.switchTo("dwA"); // 路过
      await vi.advanceTimersByTimeAsync(150);
      expect(ofB(), "路过的 tab 也去要索引 ⇒ 按住切一圈就是一圈整份读").toBe(0);
      tm.switchTo("dwB");
      expect(ofB(), "同步段里不要").toBe(0);
      await vi.advanceTimersByTimeAsync(149);
      expect(ofB(), "还没停够就要了").toBe(0);
      await vi.advanceTimersByTimeAsync(1);
      expect(ofB(), "停住了该要").toBe(1);
    } finally {
      vi.useRealTimers();
    }
  });

  // 「列宽变了」的入口：消息流尺寸变了 ⇒ 现量 `.stream-content` 宽交骨架重估；量不到宽不动。
  it("〔P3〕消息流尺寸变了 ⇒ 现量的列宽交骨架 relayout（后台 tab 也跟上）；量不到宽 ⇒ 不动", async () => {
    vi.mocked(invoke).mockImplementation(withHistoryReads(withSessionReads((cmd: string) =>
      Promise.resolve(cmd === "read_session_index" ? idx(300) : undefined),
    ) as never));
    const t = replay("cw");
    await settle();
    expect(t.skeleton, "前置：骨架要接上").not.toBeNull();
    const spy = vi.spyOn(t.skeleton!, "relayout");
    let width = 0;
    t.stream.contentElement.getBoundingClientRect = () => ({ width }) as DOMRect;
    home(tm).store.activeId = "other";
    t.stream.onViewportResize?.();
    expect(spy, "量不到宽也重估").not.toHaveBeenCalled();
    width = 640;
    t.stream.onViewportResize?.();
    expect(spy.mock.calls).toEqual([[640]]);
  });

  // 冷切停住那一帧：占位先按「没折」的高插进去、DOM 变动回调排版之后账本才拿到折叠 ⇒ 占位改高、按视口钉，同一帧多排两次版。
  // 接之前先把这个 tab 的折叠交给账本（`TurnFold.seedFolds`）⇒ 占位插进去就是折后的高，补可见区也不会去建折着的过程行。
  it("★ 接骨架：账本先拿到折叠、再插占位（不是插完再改高）", async () => {
    vi.mocked(invoke).mockImplementation(withHistoryReads(withSessionReads((cmd: string) =>
      Promise.resolve(cmd === "read_session_index" ? idx(300) : undefined),
    ) as never));
    const order: string[] = [];
    const folds = vi.spyOn(SkeletonLedger.prototype, "setFolds").mockImplementation(function (this: SkeletonLedger) {
      order.push("折叠");
      return false;
    });
    const attach = vi.spyOn(SkeletonView.prototype, "attach").mockImplementation(function (this: SkeletonView) {
      order.push("插占位");
      return 0;
    });
    onTestFinished(() => {
      folds.mockRestore();
      attach.mockRestore();
    });
    const t = replay("sf");
    await settle();
    expect(t.skeleton, "前置：骨架要接上").not.toBeNull();
    expect(order[0], `接骨架的顺序是 ${order.join(" → ")}：占位插进去的时候账本还没拿到折叠`).toBe("折叠");
    expect(order).toContain("插占位");
  });

  it("老后端（available:false · oldBackend）⇒ 不接、不再问，尾部窗口照旧（账本还在、哨兵还在）", async () => {
    vi.mocked(invoke).mockImplementation(withHistoryReads(withSessionReads((cmd: string) =>
      Promise.resolve(
        cmd === "read_session_index"
          ? { available: false, reason: "老后端", failure: "oldBackend", from: 0, end: 0, rows: [] }
          : undefined,
      ),
    ) as never));
    const t = replay("old");
    await settle();
    expect(t.skeleton).toBeNull();
    expect(t.skeletonFetch).toBe("done");
    expect(t.window.pendingCount).toBe(200);
    expect(t.stream.contentElement.querySelector(".stream-more-above")).not.toBeNull();
    tm.onBatchStart();
    tm.onBatchEnd();
    expect(indexCalls().length, "结构性失败不该再问").toBe(1);
  });

  // 「索引或清单一次瞬时失败（ssh 抖一下）⇒ 这个 tab 灰到关掉重开」⇒ 下一次触发点再问一次。
  it("★ 〔GAP1〕瞬时失败 ⇒ 下一次触发点（批结束）再问**一次**；再失败 ⇒ 定死不再问", async () => {
    vi.mocked(invoke).mockImplementation(withHistoryReads(withSessionReads((cmd: string) =>
      Promise.resolve(
        cmd === "read_session_index"
          ? { available: false, reason: "抖了一下", failure: "transport", from: 0, end: 0, rows: [] }
          : undefined,
      ),
    ) as never));
    const t = replay("flap");
    await settle();
    expect(t.skeletonFetch).toBe("again");
    tm.onBatchStart();
    tm.onBatchEnd();
    await settle();
    expect(indexCalls().length, "瞬时失败之后的下一次触发点该再问一次").toBe(2);
    expect(t.skeletonFetch).toBe("done");
    tm.onBatchStart();
    tm.onBatchEnd();
    await settle();
    expect(indexCalls().length, "重问过一次还失败 ⇒ 不再问（有界）").toBe(2);
  });

  it("🔴 seq 空间对不上（索引里同一个 seq 那一行是另一类记录）⇒ 不接 —— 不许硬对", async () => {
    vi.mocked(invoke).mockImplementation(withHistoryReads(withSessionReads((cmd: string) =>
      Promise.resolve(cmd === "read_session_index" ? idx(300, 7) : undefined),
    ) as never));
    const t = replay("shift");
    await settle();
    expect(t.skeleton).toBeNull();
    expect(t.window.pendingCount).toBe(200);
  });

  // 一个 tab 都没开（启动时 · 全关掉以后）：快捷键 · 会话头开关 · 重放批结束 · 探针都可能照来，一样都不碰谁、不问后端。
  it("没有当前 tab ⇒ Ctrl+F · Alt+↑ · 显示系统注入 · 批结束 · 探针快照什么都不做", () => {
    const view = home(tm).view;
    tm.openFind();
    tm.stepTurn(1);
    view.toggleInjected();
    view.toggleInjected();
    tm.onBatchStart();
    tm.onBatchEnd();
    expect(vi.mocked(invoke).mock.calls.filter((c) => c[0] === "chan_call"), "没有 tab 也去问后端").toEqual([]);
    expect(tm.debugSnapshot()).toBe(JSON.stringify({ active: null }));
    expect(view.trailerOf("nope")).toBeNull();
  });

  // 缺得多、正文整份重来（`onSessionWatch` → `catchUpTo` → `restartTail`）：已经拿过的骨架账本接着续 ——
  // 只要新尾段之上它没覆盖到的那一截（从上次索引的末字节要），不从 0 再要；续不上 ⇒ 这一份不用了，下一次触发点从 0 要。
  describe("★ 正文重来，骨架账本接着续", () => {
    const fromOffsets = (sid: string) =>
      indexCalls()
        .filter(([, a]) => (a as { jsonlPath: string }).jsonlPath === `/p/${sid}.jsonl`)
        .map(([, a]) => (a as { fromOffset: number }).fromOffset);
    /** 索引从 `fromOffset` 字节往后 `n` 行（第 i 行占 [10i, 10i + 10)，uuid 与 `mk` 同一套）。 */
    const idxFrom = (fromOffset: number, n: number) => ({
      available: true,
      from: fromOffset,
      end: fromOffset + n * 10,
      // 第 i 行的类与 `mk` 那一行同一个算法（重来之后取回的那一截收在账本里，接骨架前要对拍 seq 空间）
      rows: Array.from({ length: n }, (_, k) => ({ o: fromOffset + k * 10, n: 10, t: kindAt(fromOffset / 10 + k), dr: "card", u: `u${fromOffset / 10 + k}`, ch: 100, pl: 1 })),
    });
    /**
     * 一个 tab 先接上 `[0, first)` 的骨架，再从 `watchAt` 起上流（缺得多 ⇒ 正文重来）；按行号取一页答到 `end`。
     * `more`：续传那一问的答法（拿到这一刻新尾段的 floor）。
     */
    async function restarted(sid: string, first: number, watchAt: number, end: number, more: (floor: number, fromOffset: number) => unknown) {
      vi.mocked(invoke).mockImplementation(withHistoryReads(withSessionReads((cmd: string, args: Record<string, unknown>) => {
        if (cmd === "read_session_index") {
          const from = args.fromOffset as number;
          return Promise.resolve(from === 0 ? idx(first) : more(home(tm).store.tabs.get(sid)!.window.floorSeq!, from));
        }
        if (cmd === "read_session_lines") {
          const from = args.from as number;
          const until = (args.until as number | undefined) ?? end;
          return Promise.resolve({ from, next: until, eof: args.until === undefined, payloads: Array.from({ length: until - from }, (_, k) => mk(sid, from + k, `u${from + k}`)) });
        }
        return Promise.resolve(undefined);
      }) as never));
      const t0 = replay(sid);
      await settle();
      expect(t0.skeleton, "前置：骨架要接上").not.toBeNull();
      tm.onSessionWatch(LOCAL, { sid, path: `/p/${sid}.jsonl`, seq: watchAt });
      // 视口那一截取回来才换（换之前旧的那一份照摆着）
      await vi.waitFor(() => expect(home(tm).store.tabs.get(sid), "缺得多却没重来正文").not.toBe(t0), UNTIL_CEILING);
      const t = home(tm).store.tabs.get(sid)!;
      // 新的一代同样给一个「已满屏」的几何（同 `replay`），不然 jsdom 里补批会一路按行号取到第 0 行
      Object.defineProperty(t.streamEl, "scrollHeight", { value: 2000, configurable: true });
      Object.defineProperty(t.streamEl, "clientHeight", { value: 800, configurable: true });
      return t;
    }

    it("续得上 ⇒ 从上次索引的末字节只要到新尾段之上，接上", async () => {
      const t = await restarted("cs", 300, 2000, 2500, (floor, from) => idxFrom(from, floor - from / 10));
      await vi.waitFor(() => expect(fromOffsets("cs").length, "重来之后没再要骨架").toBe(2), UNTIL_CEILING);
      expect(fromOffsets("cs"), "重来之后骨架又从 0 整份要").toEqual([0, 3000]);
      await vi.waitFor(() => expect(t.skeleton, "续上了却没接").not.toBeNull(), UNTIL_CEILING);
      expect(t.skeleton!.pendingRows).toBe(t.window.floorSeq);
    });

    it("账本已经盖过新尾段 ⇒ 一问都不发，直接接上", async () => {
      const t = await restarted("cw0", 1000, 1000, 1000, () => {
        throw new Error("不该续传");
      });
      await vi.waitFor(() => expect(t.skeleton, "账本够用却没接").not.toBeNull(), UNTIL_CEILING);
      expect(fromOffsets("cw0")).toEqual([0]);
      expect(t.skeleton!.pendingRows).toBe(t.window.floorSeq);
    });

    it("续不上 ⇒ 这一份不用了：下一次触发点从 0 要", async () => {
      const t = await restarted("cf", 300, 2000, 2500, (_f, from) => ({ available: false, reason: "抖了一下", failure: "transport", from, end: from, rows: [] }));
      await vi.waitFor(() => expect(t.skeletonFetch).toBe("again"), UNTIL_CEILING);
      expect(t.skeleton).toBeNull();
      tm.onBatchStart();
      tm.onBatchEnd();
      await settle();
      // 从 0 要回来的那一份盖不到新尾段 ⇒ 从它的末字节续；还是续不上 ⇒ 不接（盖不到尾段的账本接上去，占位里那一截没有行），重问过一次 ⇒ 定死
      expect(fromOffsets("cf")).toEqual([0, 3000, 0, 3000]);
      expect(t.skeleton, "续不上也接了：占位里尾段之上那一截账本里没有").toBeNull();
      expect(t.skeletonFetch).toBe("done");
    });

    it("续传回来时已经切走 ⇒ 停着；切回来停住了再接，不重问", async () => {
      let answer!: () => void;
      const t = await restarted("cp", 300, 2000, 2500, (floor, from) => new Promise((r) => (answer = () => r(idxFrom(from, floor - from / 10)))));
      await vi.waitFor(() => expect(fromOffsets("cp")).toEqual([0, 3000]), UNTIL_CEILING);
      tm.onLine(mk("cpOther", 5, "cpo5"));
      tm.switchTo("cpOther");
      answer();
      await settle();
      expect(t.skeleton, "切走了还在后台接骨架").toBeNull();
      tm.switchTo("cp");
      await vi.waitFor(() => expect(t.skeleton, "切回来停住了该接上").not.toBeNull(), UNTIL_CEILING);
      // 接上之后从账本的末字节往后续一截（`extendIndex`：尾段之后来的行进账本，收起时交得回去）不算重问
      expect(fromOffsets("cp").filter((o) => o <= 3000), "停着的那一份直接用，不重问").toEqual([0, 3000]);
    });
  });

  it("门控：占位里的行收纳；岛（ensure 物化过的一段）里迟到的行就地建卡，不收纳", async () => {
    // 按偏移取 60 那一问一直在路上（取回中的行不算还在占位里；取不到才放回占位）
    vi.mocked(invoke).mockImplementation(withHistoryReads(withSessionReads((cmd: string) =>
      cmd === "read_session_range" ? new Promise(() => {}) : Promise.resolve(cmd === "read_session_index" ? idx(300) : undefined),
    ) as never));
    const t = replay("gate", new Set([60, 150]));
    await settle();
    const sk = t.skeleton!;
    sk.ensure(60, 5); // [55, 66) 物化（60 还没到）
    expect(sk.isPending(60)).toBe(false);
    const before = t.window.pendingCount;
    const { renderContentRecord } = await import("../../../src/frontend/ui/features/sessions/record/render-stream-record");
    const spy = renderContentRecord as unknown as ReturnType<typeof vi.fn>;
    spy.mockClear();
    tm.onLine(mk("gate", 60, "u60")); // 迟到、落在岛里 ⇒ 建卡
    expect(spy.mock.calls.map((c) => (c[0] as { seq: number }).seq)).toEqual([60]);
    tm.onLine(mk("gate", 150, "u150")); // 迟到、落在占位里 ⇒ 收纳
    expect(spy.mock.calls.length).toBe(1);
    expect(t.window.pendingCount).toBe(before + 1);
  });

  it("子步 5：物化到一段**还没到过**的行 ⇒ 按索引的字节边界要回来（从偏移读），走 onLine 全套建卡", async () => {
    vi.mocked(invoke).mockImplementation(withHistoryReads(withSessionReads((cmd: string, args?: unknown) => {
      if (cmd === "read_session_index") return Promise.resolve(idx(300));
      if (cmd === "read_session_range") {
        // 请求里不再带 `lineCount`（后端自己数）：这一段几行按夹具的行边界算（o = seq × 10、n = 10）。
        const a = args as { seqBase: number; offset: number; until: number };
        return Promise.resolve(
          Array.from({ length: (a.until - a.offset) / 10 }, (_, k) => mk("miss", a.seqBase + k, `u${a.seqBase + k}`)),
        );
      }
      return Promise.resolve(undefined);
    }) as never));
    const t = replay("miss", new Set([100, 101, 102, 150]));
    await settle();
    const { renderContentRecord } = await import("../../../src/frontend/ui/features/sessions/record/render-stream-record");
    const spy = renderContentRecord as unknown as ReturnType<typeof vi.fn>;
    spy.mockClear();
    t.skeleton!.ensure(101, 3); // [98, 105)：98/99/103/104 在账本里，100–102 没到过
    const ranges = recordReadCalls(vi.mocked(invoke).mock.calls, "read_session_range");
    // 连续缺的三行并成**一段**、一次 IPC；字节边界取自索引（o = seq×10，n = 10）
    expect(ranges).toEqual([
      { origin: "<local>", jsonlPath: "/p/miss.jsonl", offset: 1000, until: 1030, seqBase: 100 },
    ]);
    await settle();
    const rendered = spy.mock.calls.map((c) => (c[0] as { seq: number }).seq).sort((x, y) => x - y);
    expect(rendered).toEqual([98, 99, 100, 101, 102, 103, 104]);
    // 🔴 取回的是**历史**：按重放语义建卡 —— sink 不接 onRealUserInput（历史 user 卡不许自动切 tab）
    for (const c of spy.mock.calls.filter((c) => (c[0] as { seq: number }).seq >= 100 && (c[0] as { seq: number }).seq <= 102)) {
      expect((c[2] as { onRealUserInput?: unknown }).onRealUserInput).toBeUndefined();
    }
    // 150 不在这一段里 ⇒ 没被要
    expect(ranges.some((c) => c.seqBase === 150)).toBe(false);
  });

  // 系统注入那一行（101）不建卡、建一条细条：按偏移取回的那一段要与直接建出来的那一截逐行一样（开着「显示系统注入」时露的就是它）。
  it("★ 按偏移取回的一段与直接建出来的一截逐行一样：夹在中间的系统注入也取回、照建", async () => {
    const INJ = 101;
    const make = ((sid: string, seq: number, uuid: string) =>
      seq === INJ
        ? { session_id: sid, cwd: "/p", path: `/p/${sid}.jsonl`, seq, record: { t: "said", id: uuid, who: { speaker: { kind: "system", body: "注入" } }, draw: "strip", human: false } }
        : mk(sid, seq, uuid)) as typeof mk;
    const index = idx(300);
    index.rows[INJ] = { ...index.rows[INJ], t: "said", dr: "strip" } as never;
    vi.mocked(invoke).mockImplementation(withHistoryReads(withSessionReads((cmd: string, args?: unknown) => {
      if (cmd === "read_session_index") return Promise.resolve(index);
      if (cmd === "read_session_range") {
        const a = args as { jsonlPath: string; seqBase: number; offset: number; until: number };
        const sid = a.jsonlPath.replace(/^.*\//, "").replace(/\.jsonl$/, "");
        return Promise.resolve(Array.from({ length: (a.until - a.offset) / 10 }, (_, k) => make(sid, a.seqBase + k, `u${a.seqBase + k}`)));
      }
      return Promise.resolve(undefined);
    }) as never));
    const { renderContentRecord } = await import("../../../src/frontend/ui/features/sessions/record/render-stream-record");
    const spy = renderContentRecord as unknown as ReturnType<typeof vi.fn>;
    const built = async (sid: string, skip: Set<number>): Promise<unknown[]> => {
      tm = makeTM();
      const t = replay(sid, skip, make);
      await settle();
      expect(t.skeleton, "前置：骨架要接上").not.toBeNull();
      spy.mockClear();
      t.skeleton!.ensure(INJ, 3); // [98, 105)
      await settle();
      return spy.mock.calls
        .map((c) => c[0] as { seq: number; record: unknown })
        .sort((x, y) => x.seq - y.seq)
        .map((p) => [p.seq, p.record]);
    };
    const direct = await built("injDirect", new Set());
    const fetched = await built("injFetched", new Set([100, 101, 102]));
    expect(direct.map((r) => (r as [number])[0]), "正控：直接建出来的那一截带注入那一行").toContain(INJ);
    expect(fetched).toEqual(direct);
  });

  it("滚动：接上骨架后**每次**滚动都交给 fillVisible —— 不再只在离顶 800px 内才补（占位可以在中部）", async () => {
    vi.mocked(invoke).mockImplementation(withHistoryReads(withSessionReads((cmd: string) =>
      Promise.resolve(cmd === "read_session_index" ? idx(300) : undefined),
    ) as never));
    const t = replay("scroll");
    await settle();
    const spy = vi.spyOn(t.skeleton!, "fillVisible");
    Object.defineProperty(t.streamEl, "scrollTop", { value: 5000, configurable: true });
    t.streamEl.dispatchEvent(new Event("scroll"));
    expect(spy).toHaveBeenCalledTimes(1);
  });

  it("〔U3b · 步 8〕接上骨架 ⇒ 前端账本只留离尾巴最近的 200 条（〔CF2〕monitor 那一半不再登记）；丢掉的滚到时按偏移要回来、只建卡不重记账", async () => {
    vi.mocked(invoke).mockImplementation(withHistoryReads(withSessionReads((cmd: string, args?: unknown) => {
      if (cmd === "read_session_index") return Promise.resolve(idx(1100));
      if (cmd === "read_session_range") {
        // 同上：这一段几行按夹具的行边界算。
        const a = args as { seqBase: number; offset: number; until: number };
        return Promise.resolve(
          Array.from({ length: (a.until - a.offset) / 10 }, (_, k) => mk("big", a.seqBase + k, `u${a.seqBase + k}`)),
        );
      }
      return Promise.resolve(undefined);
    }) as never));
    // 尾巴 [1000,1100) 先到（钉 floor=1000），[0,1000) 后到 ⇒ 全收纳
    tm.onLine(mk("big", 1000, "u1000"));
    const el = home(tm).store.tabs.get("big")!.streamEl;
    Object.defineProperty(el, "scrollHeight", { value: 2000, configurable: true });
    Object.defineProperty(el, "clientHeight", { value: 800, configurable: true });
    tm.onBatchStart();
    for (let s = 1001; s < 1100; s++) tm.onLine(mk("big", s, `u${s}`));
    for (let s = 0; s < 1000; s++) tm.onLine(mk("big", s, `u${s}`));
    tm.onBatchEnd();
    const t = home(tm).store.tabs.get("big")!;
    expect(t.window.pendingCount).toBe(1000);
    await settle();
    expect(t.skeleton).not.toBeNull();
    // ① 前端账本：只留 seq 最高的 200 条（[800,1000)）
    expect(t.window.pendingCount).toBe(200);
    expect(t.window.peek(1)[0].seq).toBe(800);
    // ② monitor 重放缓冲不再要前端登记（每个会话都只留尾巴）⇒ 零次
    expect(vi.mocked(invoke).mock.calls.filter((c) => c[0] === "replay_keep_tail_only")).toEqual([]);
    // ③ 滚到被丢掉的那段：按偏移要回来、只建卡
    const { renderContentRecord } = await import("../../../src/frontend/ui/features/sessions/record/render-stream-record");
    const spy = renderContentRecord as unknown as ReturnType<typeof vi.fn>;
    spy.mockClear();
    t.skeleton!.ensure(300, 2); // [298, 303)
    await settle();
    expect(recordReadCalls(vi.mocked(invoke).mock.calls, "read_session_range")).toEqual([
      { origin: "<local>", jsonlPath: "/p/big.jsonl", offset: 2980, until: 3030, seqBase: 298 },
    ]);
    expect(spy.mock.calls.map((c) => (c[0] as { seq: number }).seq)).toEqual([298, 299, 300, 301, 302]);
  });

  it("大纲跳转：点到还在占位里的一条 ⇒ 先按后端给的行号物化那一段再跳", async () => {
    vi.mocked(invoke).mockImplementation(withHistoryReads(withSessionReads((cmd: string) =>
      Promise.resolve(cmd === "read_session_index" ? idx(300) : undefined),
    ) as never));
    const t = replay("jump");
    await settle();
    expect(t.skeleton!.isPending(42)).toBe(true);
    const host = (t.inputsPanel as unknown as { host: { jumpTo(to: { uuid: string; line: number }): unknown } }).host;
    // jsdom 没有 `CSS.escape`（`revealCard` 要它）；本格判的是「跳之前先物化」，找不找得到卡不在本格
    const g = globalThis as unknown as { CSS?: { escape(s: string): string } };
    g.CSS ??= { escape: (x: string) => x };
    host.jumpTo({ uuid: "u42", line: 42 });
    expect(t.skeleton!.isPending(42)).toBe(false);
  });

  // 数据源换成后端之后，这条路必须照旧通：行是后端清单给的（不是流上攒的），
  //   点**那一行**（不是直接调宿主）⇒ 先按那一行带的行号物化再跳。
  it("🔴 SE1：大纲的行来自后端清单，点到还在占位里的那一行 ⇒ 先物化那一段再跳", async () => {
    vi.mocked(invoke).mockImplementation(withHistoryReads(withSessionReads((cmd: string) =>
      Promise.resolve(
        cmd === "read_session_index"
          ? idx(300)
          : cmd === "list_user_inputs"
            ? {
                available: true,
                from: 0,
                end: 3,
                entries: [
                  { at: 70, line: 7, uuid: "u7", excerpt: "七", timestamp: "" },
                  { at: 420, line: 42, uuid: "u42", excerpt: "四十二", timestamp: "" },
                  { at: 2500, line: 250, uuid: "u250", excerpt: "二百五十", timestamp: "" },
                ],
              }
            : undefined,
      ),
    ) as never));
    const t = replay("jump2");
    await settle();
    await settle();
    const rows = [...t.inputsEl.querySelectorAll<HTMLButtonElement>(".user-input-row")];
    // 行 == 后端给的，顺序不动（流上喂的全是 assistant 行 ⇒ 前端若还在自己攒，这里一条都不会有）
    expect(rows.map((r) => r.dataset.inputUuid)).toEqual(["u7", "u42", "u250"]);
    expect(t.skeleton!.isPending(42), "夹具没落在占位里 ⇒ 下面那半是空真").toBe(true);
    const g = globalThis as unknown as { CSS?: { escape(s: string): string } };
    g.CSS ??= { escape: (x: string) => x };
    rows[1].click();
    expect(t.skeleton!.isPending(42)).toBe(false);
    expect(t.skeleton!.isPending(7), "只物化点到的那一段，不是全建").toBe(true);
  });
});


// ==========================================================================
// 〔T3 / T4〕三格后端事实在 `TabManager` 上真走一遍。
// ==========================================================================
describe("〔U4b〕容器 · 说不清 · 记录没了 —— TabManager 真走", () => {
  let tm: TabManager;
  let disk: Record<string, unknown>;
  /** 记录那一问的桩答案：`undefined` = 抛错（问不到）。它经通道问 `history-record`，`withSessionReads` 译回旧叫法。 */
  let probe: { present: boolean; root: string } | undefined;
  const tabOf = (sid: string): Tab => home(tm).store.tabs.get(sid)!;
  const btn = (): HTMLElement => document.querySelector<HTMLElement>(".tab")!;

  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    disk = {};
    probe = { present: true, root: "/h/.claude/projects" };
    vi.mocked(invoke).mockImplementation(withHistoryReads(withSessionReads(launchRenderShim((cmd: string) => {
      if (cmd === "load_config") return Promise.resolve(JSON.parse(JSON.stringify(disk)));
      // 写只交补丁（`patch_config`）：这一组不看，照默认回空。
      if (cmd === "probe_session_record")
        return probe ? Promise.resolve(probe) : Promise.reject(new Error("没有控制通道"));
      return Promise.resolve(undefined);
    }))));
    tm = makeTM();
  });

  it("★ G3 行为不回退：活着、只是不在 tmux 里的会话 ≠ 已结束（× 不露、↗ 还在）", () => {
    tm.ensureTab("c2", "/x", "p", "pi");
    tm.onFace("c2", liveFace("working", false));
    expect(btn().classList.contains("ended")).toBe(false);
    expect(btn().hasAttribute("data-reconnectable")).toBe(false);
  });

  it("★ 固定复活 ⇒ 不画点、字里零处「已结束」（界面不替那台下结论）；清单报完了照旧；那台答了已结束 ⇒ 已结束；宣告了 ⇒ 活", async () => {
    const be = groupBackend();
    be.note("pi", "p1").pinned = true;
    be.note(LOCAL, "p2").pinned = true;
    be.note(LOCAL, "p3").pinned = true;
    await be.connect(tm);
    for (const sid of ["p1", "p2", "p3"]) expect(tabOf(sid).face, "复活出来还没人说过它 ⇒ 不画点").toBeNull();
    // T4：还没人说过它们那一刻，tab 的提示句 · 状态名 · 固定空态，一处都不许说「已结束」。
    const said = (): string =>
      ["p1", "p2", "p3"].map((sid) => cardText(tm, sid)).join("\n") +
      [...document.querySelectorAll<HTMLElement>(".pin-revived-hint")].map((n) => n.textContent).join("\n");
    expect(said()).not.toContain(copyText("sessionState.ended.name"));
    // 清单报完不下结论；p3 被宣告 ⇒ 活。
    tm.markOriginSeen(LOCAL);
    tm.markOriginSeen("pi");
    tm.onFace("p3", liveFace("working", true));
    expect([tabOf("p1").face?.dot, tabOf("p2").face?.dot, tabOf("p3").face?.dot]).toEqual([undefined, undefined, "running"]);
    expect(said()).not.toContain(copyText("sessionState.ended.name"));
    // 那台答了 p1 已结束（会话流 `ended` 格）。正控：这时才出现「已结束」。
    tm.onFace("p1", goldenFace("ended"));
    expect(tabOf("p1").face?.dot).toBe("ended");
    expect(said()).toContain(copyText("sessionState.ended.name"));
  });

  it("★ 说不清：那台先报完、固定后复活 ⇒ 照旧说不清（不替那台下结论）；那台先答了已结束 ⇒ 复活出来就是已结束；远端又宣告它 ⇒ 活", async () => {
    tm.markOriginSeen("pi");
    tm.onFace("q2", goldenFace("ended")); // 那台的答早于复活到（tab 还没建，暂存）
    const be = groupBackend();
    be.note("pi", "q1").pinned = true;
    be.note("pi", "q2").pinned = true;
    await be.connect(tm);
    expect(tabOf("q1").face, "复活出来还没人说过它 ⇒ 不画点（不替那台下结论）").toBeNull();
    expect(tabOf("q2").face?.dot).toBe("ended");
    tm.onFace("q1", liveFace("working")); // 远端又宣告它：那一帧带着脸
    tm.createSkeletonTab("q1", "/x", "pi");
    expect(tabOf("q1").face?.dot).toBe("running");
  });

  it("★ 恢复只交那台；记录在不在由那台的账本重发一帧脸，界面不自己落", async () => {
    tm.ensureTab("g1", "/home/u/p", "/p/g1.jsonl", LOCAL);
    tm.onFace("g1", goldenFace("ended"));
    await home(tm).actions.resume("g1");
    expect(vi.mocked(openSession).mock.calls[0], "恢复不再带回调").toHaveLength(2);
    expect(tabOf("g1").face?.dot).toBe("ended");
  });
});


/**
 * **远端断连 ⇒ 说不清，不是已结束**（「`Unseen` 不许被显示成已结束」）。
 * 本机后端断线那一刻给那台活的 · 可重连的逐条发 `left`（说不清那一张脸）→ `TabManager.onFace`，TabManager 真走。
 */
describe("〔GP1〕那台机器看不见了 —— TabManager 真走", () => {
  let tm: TabManager;
  const tabOf = (sid: string): Tab => home(tm).store.tabs.get(sid)!;
  const titles = (): string => [...home(tm).store.tabs.keys()].map((sid) => cardText(tm, sid)).join("\n");

  beforeEach(() => {
    vi.clearAllMocks();
    localStorage.clear();
    vi.mocked(invoke).mockImplementation(withHistoryReads(withSessionReads(() => Promise.resolve(undefined))));
    tm = makeTM();
  });

  it("★ 活 / 可重连 ⇒ 说不清（字里零处「已结束」）；已结束 / 记录没了不动", () => {
    tm.ensureTab("u1", "/x", "p", "pi"); // 活
    tm.ensureTab("u2", "/x", "p", "pi");
    tm.onFace("u2", goldenFace("reconnectable")); // 可重连
    tm.ensureTab("o1", "/x", "p", "mu"); // 别的机器上的活会话
    for (const sid of ["u1", "u2"]) tm.onFace(sid, goldenFace("unseen")); // 本机后端逐条说
    expect([tabOf("u1").face?.dot, tabOf("u2").face?.dot]).toEqual(["unknown", "unknown"]);
    expect(tabOf("o1").face?.dot, "别的机器不受牵连").toBe("running");
    // 两颗的状态句都是那台的离线那一句（机器成品 `offline_said` 同一处取字）、零处「已结束」（改之前断连那一刻这里是两句「这个会话已结束」）。
    expect(titles().split(goldenFace("unseen").line).length - 1).toBe(2);
    expect(titles()).not.toContain(copyText("sessionState.ended.name"));
    // 死透了的本机后端不说：已结束 / 记录没了照旧（正控：这时才出现「已结束」）。
    tm.ensureTab("u3", "/x", "p", "pi");
    tm.onFace("u3", goldenFace("ended"));
    tm.ensureTab("u4", "/x", "p", "pi");
    tm.onFace("u4", goldenFace("ended"));
    tm.onFace("u4", goldenFace("gone"));
    expect([tabOf("u3").face?.dot, tabOf("u4").face?.dot]).toEqual(["ended", "gone"]);
    expect(titles()).toContain(copyText("sessionState.ended.name"));
  });

  it("★ 重连之后：重宣告的翻回活；那台报完清单、没有它的照旧说不清，等那台答（它在手上的 tab 里，随名单报上去）", () => {
    tm.ensureTab("r1", "/x", "p", "pi");
    tm.ensureTab("r2", "/x", "p", "pi");
    for (const sid of ["r1", "r2"]) tm.onFace(sid, goldenFace("unseen"));
    expect([tabOf("r1").face?.dot, tabOf("r2").face?.dot]).toEqual(["unknown", "unknown"]);
    tm.onFace("r1", liveFace("working")); // 重连后后端初扫重宣告 r1：那一帧带着脸
    tm.createSkeletonTab("r1", "/x", "pi");
    tm.markOriginSeen("pi"); // `sessions_replayed` ⇒ 报完了，没有 r2
    expect([tabOf("r1").face?.dot, tabOf("r2").face?.dot]).toEqual(["running", "unknown"]);
    tm.onFace("r2", goldenFace("ended")); // 那台答的已结束
    expect(tabOf("r2").face?.dot).toBe("ended");
  });

  it("★ 手上的 tab 逐台报给壳（那台不在说的它答已结束）：多一个 · 少一个才报，整份换", () => {
    const kept = (): unknown[] =>
      vi.mocked(invoke).mock.calls.filter(([c]) => c === "kept_sessions").map(([, a]) => (a as { sessions: unknown }).sessions);
    const before = kept().length;
    tm.ensureTab("k1", "/x", "p", "pi");
    tm.ensureTab("k2", "/x", "p", LOCAL);
    expect(kept().at(-1)).toEqual([
      { origin: LOCAL, sessionId: "k2" },
      { origin: "pi", sessionId: "k1" },
    ]);
    const n = kept().length;
    expect(n - before).toBe(2);
    tm.onFace("k1", goldenFace("ended"));
    expect(kept().length, "状态变了不算多一个少一个").toBe(n);
    tm.closeTab("k1");
    expect(kept().at(-1)).toEqual([{ origin: LOCAL, sessionId: "k2" }]);
  });

  // 〔GP1 问 3〕要求：「可重连 → 断连 → 重连后，tmux 里还在的那几条重新宣告为可重连（不是落已结束）」·
  // 转移表（说不清 + idle ⇒ 可重连；已结束 + idle 不动 ⇒ 次序承重）。
  it("〔TL2 · GP1 问 3〕可重连 → 断连（说不清）→ 重连：先重宣告 idle、再报完清单 ⇒ 可重连；tmux 不在的那条 ⇒ 已结束", () => {
    tm.ensureTab("k1", "/x", "p", "pi");
    tm.ensureTab("k2", "/x", "p", "pi");
    tm.onFace("k1", goldenFace("reconnectable"));
    tm.onFace("k2", goldenFace("reconnectable"));
    for (const sid of ["k1", "k2"]) tm.onFace(sid, goldenFace("unseen"));
    expect([tabOf("k1").face?.dot, tabOf("k2").face?.dot]).toEqual(["unknown", "unknown"]);
    // emitter 那一笔：k1 的 tmux 还在 ⇒ idle 格；k2 不在 ⇒ ended 格；**然后**才是 listed 格。
    tm.onFace("k1", goldenFace("reconnectable"));
    tm.onFace("k2", goldenFace("ended"));
    tm.markOriginSeen("pi");
    expect([tabOf("k1").face?.dot, tabOf("k2").face?.dot]).toEqual(["exited", "ended"]);
    const k1Title = home(tm).bar.tabButtons.get("k1")!.root.title;
    expect(k1Title, "重连后 tmux 还在的那条被说成已结束了").not.toContain(copyText("sessionState.ended.name"));
  });
});


// **接线判据**：主窗口主区（`features/sessions/sessions-wiring.ts`，`main.ts` 等它建好）起步那几行（标本机清单报完 · 两个新事件交给 TabManager）没有 DOM 判据够得着 ⇒ 读源码数调用点，两向恰好一处。
describe("〔U4b〕主窗口主区接线", () => {
  it("★ 脸 · 清单报完（本机远端同一格）· 各台都报完那一拍各恰一处；本机不再另拉清单", () => {
    const main = readFileSync(resolve(REPO_ROOT, "src/frontend/ui/features/sessions/sessions-wiring.ts"), "utf8");
    const n = (needle: string): number => main.split(needle).length - 1;
    expect([
      n("      tabs.onFace(sessionId, face);"),
      n("    onOriginSessionsListed: (origin) => tabs.markOriginSeen(origin),"), // 那一格只说哪台报完了
      n("      if (f.allListed) tabs.markAllListed();"), // 本机后端那一句「各台都报完」只记下、不在这里判：别的台可能还没在自己那条流上报完
      n("  tabs.onAllListed = () => startup?.onAllListed();"), // 那一刻由 TabManager 认（每台都在自己那条流上报完了）：交「启动时记住的那一格」
      n("startup?.onAllListed()"), // 不许别处绕过那一刻直接判
    ]).toEqual([1, 1, 1, 1, 1]);
  });
  // 机器离线条照各台的状态成品（离线 · 几条状态不明都是本机后端说的）主窗接一处；独立查看窗不建标签页，看不见走它那一条订阅（`followSession` 的 `sight`）。
  it("★〔GP1〕机器状态接到栏：主区（sessions-wiring.ts）恰一处 · entry-viewer.ts 零处（不建标签页）", () => {
    const n = (file: string, needle: string): number =>
      readFileSync(resolve(REPO_ROOT, file), "utf8").split(needle).length - 1;
    expect([
      n("src/frontend/ui/features/sessions/sessions-wiring.ts", "tabs.machineChanged(origin, m);"),
      n("src/frontend/ui/entry-viewer.ts", "TabManager"),
    ]).toEqual([1, 0]);
  });
});


/**
 * **没接骨架的 tab 按行号往下取**（`TabStreamView.fetchBelow` · `read_session_lines`）。
 *
 * 要求：「无索引会话的重放缓冲上界（要先有不依赖索引的取回路）」
 * 「⇒ **级 3 是判据**：任何一个订阅侧缓冲都要有上界」—— monitor 的重放缓冲从此每个会话只留尾巴，
 * F5 之后更早的正文就只剩这一条路回来；它不成立，上界就是「丢了就没了」。
 */
describe("〔CF2〕没接骨架的 tab：按行号往下取", () => {
  let tm: TabManager;
  /** 帧换成手摇的（`fillAbove` 补完一批靠 rAF 自链复检）：用例收场时没摇的帧丢掉，不漏进下一条的计数。 */
  let frames: FrameRequestCallback[] = [];
  beforeEach(() => {
    vi.clearAllMocks();
    frames = [];
    vi.stubGlobal("requestAnimationFrame", (cb: FrameRequestCallback) => frames.push(cb));
    tm = makeTM();
  });
  afterEach(() => {
    vi.unstubAllGlobals();
    vi.mocked(invoke).mockResolvedValue(undefined as never);
  });
  /** 摇一帧：此刻排着的那几个回调跑一遍。 */
  const oneFrame = (): void => {
    const due = frames;
    frames = [];
    for (const cb of due) cb(0);
  };

  const mk = (sid: string, seq: number, origin?: string) =>
    ({
      session_id: sid,
      cwd: "/p",
      path: `/p/${sid}.jsonl`,
      seq,
      ...(origin ? { origin } : {}),
      record: { t: "reply", id: `${sid}-${seq}` } as never,
    }) as never;
  /** 一直摇到停：在途的读落下来（让几拍）、排着的帧跑完，连着几拍都没有新排的帧为止。 */
  const settle = async (): Promise<void> => {
    for (let quiet = 0; quiet < 3; ) {
      await new Promise((r) => setTimeout(r, 0));
      if (frames.length === 0) quiet++;
      else {
        quiet = 0;
        oneFrame();
      }
    }
  };
  const asks = () => recordReadCalls(vi.mocked(invoke).mock.calls, "read_session_lines");
  /** 后端答：`[from, until)` 里每一行都可显示（seq 就是行号）。 */
  const answerAll = (sid: string, origin?: string) =>
    withSessionReads((cmd: string, args?: Record<string, unknown>) => {
      const a = args as { from: number; until: number } | undefined;
      return Promise.resolve(
        cmd === "read_session_lines"
          ? {
              from: a!.from,
              next: a!.until,
              eof: false,
              payloads: Array.from({ length: a!.until - a!.from }, (_, k) => mk(sid, a!.from + k, origin)),
            }
          : undefined,
      );
    }) as never;

  it("★ L3：账尽 ＋ 最老那一条不是第 0 行 ⇒ 问 [floor − 200, floor)；回来的进账本、补上屏；问到第 0 行就不再问", async () => {
    pinClock();
    vi.mocked(invoke).mockImplementation(answerAll("lb"));
    tm.onLine(mk("head", 1)); // 首个 tab ⇒ active
    tm.onLine(mk("lb", 300)); // 后台 tab：非批期直渲、钉 floor = 300；账本空
    const t = home(tm).store.tabs.get("lb")!;
    expect(t.window.pendingCount).toBe(0);
    expect(t.window.wantsBelow).toBe(true);
    const { renderContentRecord } = await import("../../../src/frontend/ui/features/sessions/record/render-stream-record");
    const spy = renderContentRecord as unknown as ReturnType<typeof vi.fn>;
    spy.mockClear();
    tm.switchTo("lb"); // jsdom 恒不可滚 ⇒ R-2 踢一脚
    oneFrame(); // 切进来那一脚补批在下一帧（同步段不读几何）
    expect(asks()).toEqual([{ origin: "<local>", jsonlPath: "/p/lb.jsonl", from: 100, until: 300, leftMs: 60_000 }]);
    await settle();
    // 回来的 200 条补上了屏（渲染窗口向下扩到 100）；之后接着问 [0, 100)，到第 0 行为止
    expect(t.window.floorSeq).toBe(0);
    expect(asks()).toEqual([
      // `leftMs`：往上翻一件一问，交整份（`TabStreamView.BELOW_BUDGET_MS`）
      { origin: "<local>", jsonlPath: "/p/lb.jsonl", from: 100, until: 300, leftMs: 60_000 },
      { origin: "<local>", jsonlPath: "/p/lb.jsonl", from: 0, until: 100, leftMs: 60_000 },
    ]);
    const rendered = new Set(spy.mock.calls.map((c) => (c[0] as { seq: number }).seq));
    for (let s = 0; s < 300; s++) expect(rendered.has(s), `第 ${s} 行没上屏`).toBe(true);
    // 🔴 取回的是历史：建卡的 sink 不接 onRealUserInput（不自动切 tab）
    for (const c of spy.mock.calls) {
      expect((c[2] as { onRealUserInput?: unknown }).onRealUserInput).toBeUndefined();
    }
    expect(t.window.belowState).toEqual({ kind: "none" });
    expect(t.stream.contentElement.querySelector(".stream-more-above")).toBeNull();
    // 到顶了：再怎么踢也不再问
    home(tm).view.activate(t);
    await settle();
    expect(asks().length).toBe(2);
  });

  it("主人拆掉以后，排着的补批复检不再往下问", async () => {
    vi.mocked(invoke).mockImplementation(answerAll("dz"));
    tm.onLine(mk("head", 1)); // 首个 tab ⇒ active
    tm.onLine(mk("dz", 300)); // 后台 tab：账本空、想往下问
    tm.switchTo("dz");
    oneFrame(); // 切进来那一脚：问 [100, 300)
    await new Promise((r) => setTimeout(r, 0)); // 那一问落下来：补上屏、排下一帧复检
    expect(frames.length, "前提：落下来之后排了下一帧复检").toBeGreaterThan(0);
    tm.dispose();
    vi.mocked(invoke).mockClear();
    await settle();
    expect(asks(), "拆掉之后又问了").toEqual([]);
  });

  it("★ L3：问回来的那一段全是不显示的记录（floor 不动）⇒ 下一问接着往下、不原地重问；问到第 0 行为止、之后再踢也不问", async () => {
    // 后端答：那一段一条可显示的都没有（seq 里本来就有不显示的记录占的号）
    vi.mocked(invoke).mockImplementation(withSessionReads((cmd: string, args?: Record<string, unknown>) => {
      const a = args as { from: number; until: number } | undefined;
      return Promise.resolve(
        cmd === "read_session_lines" ? { from: a!.from, next: a!.until, eof: false, payloads: [] } : undefined,
      );
    }) as never);
    tm.onLine(mk("head", 1));
    tm.onLine(mk("nd", 450)); // floor = 450
    const t = home(tm).store.tabs.get("nd")!;
    tm.switchTo("nd");
    await settle();
    expect(
      asks().map((a) => [(a as { from: number }).from, (a as { until: number }).until]),
      "floor 不动时按 floor 原地重问 ⇒ 无限循环；这里要的是一问接一问往下，到 0 为止",
    ).toEqual([
      [250, 450],
      [50, 250],
      [0, 50],
    ]);
    expect(t.window.floorSeq, "一条可显示的都没取回来，floor 不该动").toBe(450);
    expect(t.window.belowState).toEqual({ kind: "none" });
    home(tm).view.activate(t);
    await settle();
    expect(asks().length, "到顶了还在问").toBe(3);
  });

  it("★ L3：问不动（老后端 / 断了）⇒ 〔GAP1〕下一次上翻再问一次；连续第二次才哨兵说原因、不再自动重问；切走再切回来才再问一次", async () => {
    pinClock();
    vi.mocked(invoke).mockImplementation(withSessionReads((cmd: string) =>
      cmd === "read_session_lines"
        ? Promise.reject(new Error("那台后端还不认这条查询"))
        : Promise.resolve(undefined)) as never);
    tm.onLine(mk("head", 1));
    tm.onLine(mk("fb", 50));
    const t = home(tm).store.tabs.get("fb")!;
    tm.switchTo("fb");
    await settle();
    expect(asks().length).toBe(1);
    // 第一次失败：不定死，下一次触发点（上翻）再问同一段 —— 恰好一次。
    expect(t.window.belowState).toEqual({ kind: "maybe" });
    (home(tm).view as unknown as { fillAbove(t: unknown): void }).fillAbove(t);
    await settle();
    expect(asks().length, "第一次失败之后的下一次上翻该再问一次").toBe(2);
    expect(asks()[1]).toEqual(asks()[0]);
    // 失败经通道那一跳说（`chan-caller.ts::saidFrom` 带上对端的码），原因那一句原样在里面。
    expect(t.window.belowState).toEqual({ kind: "failed", reason: expect.stringContaining("那台后端还不认这条查询") });
    expect(t.stream.contentElement.querySelector(".stream-more-above")?.textContent).toContain(
      "那台后端还不认这条查询",
    );
    // 连续第二次失败之后：上翻（fillAbove 的每一个入口）不自动重问
    (home(tm).view as unknown as { fillAbove(t: unknown): void }).fillAbove(t);
    (home(tm).view as unknown as { fillAbove(t: unknown): void }).fillAbove(t);
    expect(asks().length, "连续两次失败之后的上翻不许自己重问（否则是一个无界的重试环）").toBe(2);
    home(tm).view.activate(t);
    oneFrame(); // 切进来那一脚补批在下一帧（同步段不读几何）
    expect(asks().length, "activate 自己就是「切进来」—— 这一脚允许重问").toBe(3);
  });

  it("★ L3：回来的行里**见过**的（被修剪出账本的）直接放回账本、不再过 onLine；没见过的走 onLine", async () => {
    vi.mocked(invoke).mockImplementation(answerAll("seen"));
    tm.onLine(mk("head", 1));
    tm.onLine(mk("seen", 250));
    const t = home(tm).store.tabs.get("seen")!;
    t.seenSeqs.add(240); // 模拟：240 见过，但已被修剪出账本
    const onLine = vi.spyOn(tm, "onLine");
    tm.switchTo("seen");
    await settle();
    const fed = onLine.mock.calls.map((c) => (c[0] as { seq: number }).seq);
    expect(fed).not.toContain(240);
    expect(fed).toContain(239);
    const { renderContentRecord } = await import("../../../src/frontend/ui/features/sessions/record/render-stream-record");
    const rendered = (renderContentRecord as unknown as ReturnType<typeof vi.fn>).mock.calls.map(
      (c) => (c[0] as { seq: number }).seq,
    );
    expect(rendered, "见过的那一条也要上屏（放回账本 ⇒ 补批建卡）").toContain(240);
  });

  it("★ S3′：会话流丢过格（`onStreamGap`）⇒ 只补在看的那个 tab（流上只有它的行）：账本整份出账、从见过的最大行号 + 1 起往后取到 eof；后台 tab · 别的机器的 tab 不动", async () => {
    const pages = new Map<string, number>();
    vi.mocked(invoke).mockImplementation(withSessionReads((cmd: string, args?: Record<string, unknown>) => {
      const a = args as { jsonlPath: string; from: number; until?: number } | undefined;
      if (cmd !== "read_session_lines") return Promise.resolve(undefined);
      // 往后那一问（不给 until）：每份会话两段，第二段到 eof
      const n = (pages.get(a!.jsonlPath) ?? 0) + 1;
      pages.set(a!.jsonlPath, n);
      const sid = a!.jsonlPath.slice(3, -6); // "/p/<sid>.jsonl"
      const from = a!.from;
      return Promise.resolve({
        from,
        next: from + 2,
        eof: n >= 2,
        payloads: [mk(sid, from), mk(sid, from + 1)],
      });
    }) as never);
    tm.onLine(mk("bg1", 1)); // 头一个 tab（下面换成后台）
    tm.onLine(mk("gp", 100)); // 钉 floor = 100
    tm.onBatchStart();
    for (let s = 50; s < 55; s++) tm.onLine(mk("gp", s)); // < floor ⇒ 收纳进账本
    tm.onBatchEnd();
    tm.onLine(mk("bg2", 1));
    tm.onLine(mk("far", 7, "box"));
    const t = home(tm).store.tabs.get("gp")!;
    const far = home(tm).store.tabs.get("far")!;
    expect(t.window.pendingCount).toBeGreaterThan(0);
    // 在看的是 gp；bg1 · bg2 是两个后台 tab（平时收不到行；这里各见过一行）。只换在看的那一格，不走切 tab 那一路（那一路自己会补）。
    home(tm).store.activeId = "gp";
    const { renderContentRecord } = await import("../../../src/frontend/ui/features/sessions/record/render-stream-record");
    const spy = renderContentRecord as unknown as ReturnType<typeof vi.fn>;
    spy.mockClear();
    tm.onStreamGap("<local>");
    expect(t.window.pendingCount, "账本没出账 —— 里面可能夹着洞").toBe(0);
    await settle();
    // 只补在看的那个，从它见过的最大行号 + 1 起、到 eof 为止；后台 tab 一问都不问（不把积压整段拉回、建卡）
    const of = (path: string) =>
      asks()
        .filter((a) => (a as { jsonlPath: string }).jsonlPath === path)
        .map((a) => (a as { from: number; until?: number }));
    // `leftMs` 另判（下面那条「一件事一个总期限」）：这里只看问的是哪几段。
    const noLeft = (a: object): object => {
      const { leftMs: _left, ...rest } = a as { leftMs?: number };
      return rest;
    };
    expect(of("/p/gp.jsonl").map(noLeft)).toEqual([
      { origin: "<local>", jsonlPath: "/p/gp.jsonl", from: 101 },
      { origin: "<local>", jsonlPath: "/p/gp.jsonl", from: 103 },
    ]);
    expect(of("/p/bg1.jsonl"), "后台 tab 被整段补回").toEqual([]);
    expect(of("/p/bg2.jsonl"), "后台 tab 被整段补回").toEqual([]);
    expect(
      spy.mock.calls.some((c) => (c[0] as { session_id: string }).session_id.startsWith("bg")),
      "给后台 tab 建了卡",
    ).toBe(false);
    const rendered = spy.mock.calls
      .map((c) => c[0] as { seq: number; session_id: string })
      .filter((p) => p.session_id === "gp")
      .map((p) => p.seq);
    expect(rendered).toEqual([101, 102, 103, 104]);
    expect(far.seenSeqs.has(7), "别的机器的 tab 被动了").toBe(true);
    expect(asks().every((a) => (a as { jsonlPath: string }).jsonlPath !== "/p/far.jsonl")).toBe(true);
  });

  /**
   * 〔「一次调用一个绝对时刻……`Duration` 跨跳传递时每一跳都会重新开始计时 —— 那正是病 2 的机制」〕
   * **往后补是一件事、一个总期限**：每一问交的是「那一件还剩多少」（越往后越少，不重新计时）；
   * 总期限过了还没到末尾 ⇒ 不再问（停下、记一行）。正控：期限之内、到末尾就停（上面那条 S3′）。
   * 钟面用替身（`performance.now` 每被读一次走 25 秒），不等真时间。
   */
  it("★ DL1：丢格之后往后补 —— 每问交剩下的、越来越少；总期限一过就不再问", async () => {
    vi.mocked(invoke).mockImplementation(withSessionReads((cmd: string, args?: Record<string, unknown>) =>
      Promise.resolve(
        cmd === "read_session_lines"
          ? // 第 30 行到头：期限一直在的话（每页重新计时那一形）会一路问到这里 —— 问 20 次、干净地红，而不是无限问下去把 worker 撑爆
            { from: Number(args!.from), next: Number(args!.from) + 1, eof: Number(args!.from) >= 30, payloads: [mk("dl", Number(args!.from))] }
          : undefined,
      )) as never);
    tm.onLine(mk("dl", 10));
    let clock = 1_000_000;
    const now = vi.spyOn(performance, "now").mockImplementation(() => (clock += 25_000));
    try {
      tm.onStreamGap("<local>");
      await settle();
    } finally {
      now.mockRestore();
    }
    const lefts = asks()
      .filter((a) => (a as { jsonlPath: string }).jsonlPath === "/p/dl.jsonl")
      .map((a) => (a as { leftMs: number }).leftMs);
    expect(lefts.length, "一问都没问 / 总期限没生效（一直在问）").toBeGreaterThan(0);
    expect(lefts.length, "总期限 120 秒、钟每读一次走 25 秒 —— 问不过 5 次").toBeLessThanOrEqual(5);
    expect(lefts[0], "第一问交的不是那一件的整份（减去起算到第一问之间走的那一格）").toBeLessThanOrEqual(120_000);
    for (let i = 1; i < lefts.length; i++) {
      expect(lefts[i], `第 ${i + 1} 问没比上一问少 —— 每页重新计时了`).toBeLessThan(lefts[i - 1]);
    }
    expect(lefts.every((l) => l > 0), "过了期限还在问").toBe(true);
  });

  it("★ L4：取回的历史行 · 实时行都不改那台的脸（活不活只由那台的帧说）", async () => {
    vi.mocked(invoke).mockImplementation(answerAll("rm", "box"));
    tm.onLine(mk("head", 1));
    tm.onLine(mk("rm", 80, "box"));
    const t = home(tm).store.tabs.get("rm")!;
    tm.onFace("rm", goldenFace("ended"));
    expect(t.face?.dot).toBe("ended");
    tm.switchTo("rm"); // 往下取 [0, 80)：80 条远端历史行
    await settle();
    expect(asks().length).toBeGreaterThan(0);
    expect(t.face?.dot, "取回来的历史行把已结束的远端 tab 翻活了").toBe("ended");
    tm.onLine(mk("rm", 81, "box")); // 实时行
    expect(t.face?.dot, "实时行也不翻活").toBe("ended");
  });
});


/**
 * **前端账本有上界**（`live-window.ts::PENDING_CAP` / `PENDING_KEEP`）。
 *
 * 要求：「⇒ **级 3 是判据**：任何一个订阅侧缓冲都要有上界，满了必须落级 1 或级 2，
 * **不许静默堆**」—— 出账的那些往上翻时按行号取回（上面那一组 L3），所以这是级 2 不是「丢了就没了」。
 */
describe("〔CF2〕前端账本的上界", () => {
  it("★ 超过 CAP 就只留 seq 最高的 KEEP 条（乱序到达也按 seq 留）；「到顶了」随之回到「下面可能还有」", async () => {
    const { TailWindow, PENDING_CAP, PENDING_KEEP } = await import("../../../src/frontend/ui/features/sessions/record/live-window");
    expect(PENDING_KEEP).toBeLessThan(PENDING_CAP);
    const w = new TailWindow();
    w.pinFloor(100_000);
    w.markFetchedBelow(0); // 先当作「到顶了」
    expect(w.belowState).toEqual({ kind: "none" });
    const mk = (seq: number) => ({ session_id: "s", cwd: null, path: "/p/s.jsonl", seq, record: {} }) as never;
    // 尾部优先那种到达序：高的一段先到，低的一段后到
    for (let s = PENDING_CAP; s < PENDING_CAP * 2; s++) w.defer(mk(s));
    expect(w.pendingCount, "刚好 CAP 条不修").toBe(PENDING_CAP);
    w.defer(mk(0)); // 第 CAP + 1 条（最低的）⇒ 修
    expect(w.pendingCount).toBe(PENDING_KEEP);
    expect(w.peek(1)[0].seq, "留下的不是 seq 最高的那些").toBe(PENDING_CAP * 2 - PENDING_KEEP);
    expect(w.belowState, "出过账了却还说「到顶了」—— 往上翻不会去取").toEqual({ kind: "maybe" });
  });
});
