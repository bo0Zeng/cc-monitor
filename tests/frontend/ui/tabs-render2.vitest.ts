// 标签页的判据（vitest + jsdom，真 TabManager）：〔RENDER2〕从头重读整份重来 · 去重集是区间 · 物化一批按正文字符截 · `SeqSet.maxBelow`。
// 替身与夹具住 `tabs-rig-mocks.ts` · `tabs-rig.ts`（几份标签页判据共用）。

import { describe, it, expect, vi } from "vitest";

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


import { home, makeTM } from "./tabs-rig";
import type { FileChange } from "../../../src/frontend/ui/generated/FileChange";


// ===== 记录文件从头重读 ⇒ 后端行号从 0 重数 ⇒ tab 整份重来 =====
// 要求：「seq ＝ 当前文件里的行号，截断即换代，先发一帧『这份文件重写了』再从 0 重投」。
// 入口只剩按 seq 那一道去重 ⇒ 不重来的话，新的一代的第 0 行会被旧的一代的第 0 行挡掉（渲染内核在本文件里是替身，数它收到了谁）。
describe("〔RENDER2〕从头重读 ⇒ tab 整份重来", () => {
  const mk = (seq: number, uuid: string) =>
    ({ session_id: "rr-sid", cwd: "/p", path: "/p/rr-sid.jsonl", seq, record: { t: "reply", id: uuid } }) as never;
  const rendered = async (): Promise<string[]> => {
    const { renderContentRecord } = await import("../../../src/frontend/ui/features/sessions/record/render-stream-record");
    return (renderContentRecord as unknown as ReturnType<typeof vi.fn>).mock.calls.map(
      (c) => (c[0] as { record: { id: string } }).record.id,
    );
  };

  it("截短 / 改写 ⇒ 新的一代的第 0 行建卡、换了新的 Tab 对象；「不见了」⇒ 不重来", async () => {
    for (const change of ["truncated", "rewritten", "gone"] satisfies FileChange[]) {
      vi.clearAllMocks();
      const tm = makeTM();
      for (const [s, u] of [[0, "a"], [1, "b"]] as const) tm.onLine(mk(s, u));
      const old = home(tm).store.tabs.get("rr-sid")!;
      tm.onRecordFileReread("rr-sid", change);
      tm.onLine(mk(0, "z"));
      const again = change !== "gone";
      expect(await rendered(), change).toEqual(again ? ["a", "b", "z"] : ["a", "b"]);
      expect(home(tm).store.tabs.get("rr-sid") !== old, `${change}：在途那几趟认的是「表里还是不是它」`).toBe(again);
    }
  });
});


// ===== 每个 tab 的去重集有上界 =====
// 要求：「`seenSeqs` 换成区间集，上界就变成『段数』…… 不可显示的行照占 seq 却不发 payload，
// 每一处都留一个洞」⇒ monitor 在 payload 上说出前面那一段（`skipped_from`），前端记成区间。
describe("〔RENDER2〕去重集是区间、收全了的会话收成一段", () => {
  it("SeqSet 与朴素 Set 逐号相等（随机加点 / 加段）", async () => {
    const { SeqSet } = await import("../../../src/frontend/ui/features/sessions/record/live-window");
    let x = 12345;
    const rnd = (n: number): number => ((x = (x * 1103515245 + 12345) % 2147483648) % n);
    for (let round = 0; round < 50; round++) {
      const set = new SeqSet();
      const naive = new Set<number>();
      for (let k = 0; k < 40; k++) {
        const lo = rnd(200);
        const hi = rnd(3) === 0 ? lo + 1 + rnd(20) : lo + 1;
        if (hi === lo + 1) set.add(lo);
        else set.addRange(lo, hi);
        for (let s = lo; s < hi; s++) naive.add(s);
      }
      for (let s = -2; s < 230; s++) expect(set.has(s), `round ${round} seq ${s}`).toBe(naive.has(s));
      expect(set.max).toBe(Math.max(-1, ...naive));
    }
  });

  it("按启动重放的到达序（末块先发、块内升序）喂一份每 7 行一条不可显示的会话 ⇒ 1 段；不带 skipped_from ⇒ 段数 == 洞数 + 1", () => {
    const N = 700;
    const hidden = (s: number): boolean => s % 7 === 3;
    const blocks = [[600, 700], [300, 600], [0, 300]];
    for (const say of [true, false]) {
      const tm = makeTM();
      for (const [lo, hi] of blocks) {
        let run: number | undefined; // 块内连着的不可显示那一段（monitor `SkipRuns` 同形；块首不认）
        for (let s = lo; s < hi; s++) {
          if (hidden(s)) {
            run ??= s;
            continue;
          }
          tm.onLine({
            session_id: "sq",
            cwd: "/p",
            path: "/p/sq.jsonl",
            seq: s,
            record: { t: "reply", id: `sq-${s}` },
            ...(say && run !== undefined ? { skipped_from: run } : {}),
          } as never);
          run = undefined;
        }
      }
      const seen = home(tm).store.tabs.get("sq")!.seenSeqs;
      const holes = [...Array(N).keys()].filter(hidden).length;
      expect(seen.segments, say ? "说了" : "没说").toBe(say ? 1 : holes + 1);
    }
  });
});


// ===== 批的第二道闸：急路要当场物化的正文字符 =====
// 要求：「批的闸门应是字节预算（或『字节 ＋ 条数』双闸）」＋ 同节「要做的话闸的单位该换成『急路要物化的正文字符』」。
describe("〔RENDER2〕物化一批按正文字符截", () => {
  it("两条长正文合起来超预算 ⇒ 第一截只有最高那条、第二截是另一条连同其余短的 ⇒ 建卡顺序 == 手算的 [149, 129‥148, 109‥128, …]", async () => {
    const { renderContentRecord } = await import("../../../src/frontend/ui/features/sessions/record/render-stream-record");
    const spy = renderContentRecord as unknown as ReturnType<typeof vi.fn>;
    const tm = makeTM();
    tm.onLine({ session_id: "bgA", cwd: "/p", path: "/p/bgA.jsonl", seq: 0, record: { t: "reply", id: "a0" } } as never);
    tm.onBatchStart();
    const big = 40 * 1024; // 两条合起来超过 64 Ki，各自一条不超
    for (let s = 0; s < 150; s++) {
      const text = s >= 148 ? "x".repeat(big) : "y";
      tm.onLine({
        session_id: "bgB",
        cwd: "/p",
        path: "/p/bgB.jsonl",
        seq: s,
        record: { t: "reply", id: `b${s}`, blocks: [{ type: "text", text }] },
      } as never);
    }
    tm.onBatchEnd();
    spy.mockClear();
    tm.switchTo("bgB");
    const order = spy.mock.calls.map((c) => (c[0] as { seq: number }).seq);
    // 冷开一截 20 条、一次同步调用至多 8 截（jsdom 恒不满一屏 ⇒ 8 截建满）：第一截被预算截成只有 149，之后每截 20 条、截内升序
    const chunk = (hi: number): number[] => Array.from({ length: 20 }, (_, i) => hi - 19 + i);
    expect(order).toEqual([149, ...[148, 128, 108, 88, 68, 48, 28].flatMap(chunk)]);
  });
});


describe("SeqSet.maxBelow：见过的、比 x 小的最大行号", () => {
  it("落在段里 ⇒ x − 1；落在洞里 ⇒ 前一段的末尾；之前什么都没有 ⇒ -1", async () => {
    const { SeqSet } = await import("../../../src/frontend/ui/features/sessions/record/live-window");
    const set = new SeqSet();
    expect(set.maxBelow(5)).toBe(-1);
    set.addRange(0, 10);
    set.addRange(50, 60);
    expect(set.maxBelow(5)).toBe(4);
    expect(set.maxBelow(10)).toBe(9);
    expect(set.maxBelow(30)).toBe(9);
    expect(set.maxBelow(50)).toBe(9);
    expect(set.maxBelow(55)).toBe(54);
    expect(set.maxBelow(100)).toBe(59);
    expect(set.maxBelow(0)).toBe(-1);
  });
});
