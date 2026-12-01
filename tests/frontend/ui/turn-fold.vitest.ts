// 大折叠（按段）：一轮里被露着的正文隔开的每一段过程各收进一行（后端给的露着的、段与行上的字，界面不按卡型猜、不自己划段）；
// 正在跑的那一轮尾巴那一段也折着；点过程行这一段单独记住、跑完不收；跳卡 / 查找落在折着的过程里自动展开；点「失败 ×N」滚到第一处失败；
// 默认开关（Ctrl+O）全部摊开 / 收回；哪张卡归哪段只照后端每段的 ids 查（ESC 回退框露着、不断后面的段）；续取从还没收尾的那一轮起、整轮替换。
// 轮次刻度（§5.2.6）：一轮一格、超过 60 轮并格 · 当前那一轮 · 在等你的那一格琥珀 · 点了 / Alt+↑↓ 跳 · 悬停卡在左侧。
import { describe, it, expect, beforeEach, vi } from "vitest";
import { TurnFold, PROC_LINE_CLASS, setProcessExpandedDefault, fillDur } from "../../../src/frontend/ui/features/sessions/record/turn-fold";
import { revealCard } from "../../../src/frontend/ui/features/sessions/record/views/session-viewer";
import { TurnRail, railGroups, RAIL_MAX_TICKS } from "../../../src/frontend/ui/features/sessions/record/turn-rail";
import { placeFloat } from "../../../src/frontend/ui/kit/place";

/** 轮次刻度的悬停卡：左侧、竖直居中、间距 6（`tooltip.ts` 的 PLACEMENT 表）。 */
const placeCardLeft = (host: DOMRect, tip: { width: number; height: number }, view: { width: number; height: number }) => placeFloat({ rect: host, side: "left", align: "center", gap: 6 }, tip, view);
import type { TurnsResult } from "../../../src/frontend/ui/features/sessions/session-reads";
import type { FoldSegment } from "../../../src/frontend/ui/generated/sessions/FoldSegment";
import type { TurnRow } from "../../../src/frontend/ui/generated/sessions/TurnRow";
import { renderContentRecord, type StreamSink } from "../../../src/frontend/ui/features/sessions/record/render-stream-record";
import { RecordTimeline } from "../../../src/frontend/ui/features/sessions/record/record-timeline";
import { estimateFromFacts, setInjectedShown } from "../../../src/frontend/ui/features/sessions/record/height-estimate";
import { LOCAL } from "../../../src/frontend/ui/ipc/origin";
import type { JsonlLinePayload } from "../../../src/frontend/ui/events";
import { copyText } from "../../../src/frontend/ui/copy-table";

const turn = (uuid: string, at: number, over: Partial<TurnRow> = {}): TurnRow => ({
  at,
  line: 0,
  uuid,
  start: "2026-10-06T02:01:00Z",
  end: "2026-10-06T02:04:02Z",
  startText: "02:01",
  said: "改一下",
  tools: 2,
  thinking: 1,
  agents: 0,
  background: 0,
  retries: 0,
  shown: [],
  reply: "",
  done: true,
  phase: "idle",
  folds: [seg(uuid)],
  ...over,
});

/** 后端给的行号：照 `seqs`（uuid ⇒ 行号）填上每一轮开头与每段两头的行号（判据里写 uuid 好读）。 */
function lined(seqs: ReadonlyMap<string, number>, turns: TurnRow[]): TurnRow[] {
  const at = (u: string): number => seqs.get(u) ?? 9_999;
  return turns.map((t) => ({
    ...t,
    line: at(t.uuid),
    folds: t.folds.map((f) => ({ ...f, afterLine: at(f.after), untilLine: f.until === null ? null : at(f.until) })),
  }));
}

/** 一段过程（缺省：跟在 `after` 后面、工具 ×2、收尾了）。 */
function seg(after: string, over: Partial<FoldSegment> = {}): FoldSegment {
  return {
    after,
    afterLine: 0,
    untilLine: null,
    parts: [
      { text: "头", tone: "plain" },
      { text: "工具 ×2", tone: "plain" },
    ],
    span: { text: "02:01–02:04 · {dur}", from: 0, to: 182_000 },
    phase: "idle",
    until: null,
    firstFail: null,
    ids: [],
    ...over,
  };
}

function card(cls: string, uuid?: string): HTMLElement {
  const el = document.createElement("div");
  el.className = `card ${cls}`;
  if (uuid) el.setAttribute("data-id", uuid);
  return el;
}

function rig(cards: HTMLElement[], reads: TurnsResult[]) {
  const content = document.createElement("div");
  content.append(...cards);
  document.body.replaceChildren(content);
  const read = vi.fn(async (_o: unknown, _p: string, _from: number): Promise<TurnsResult> => reads.shift() ?? { available: false, reason: "x" });
  const fold = new TurnFold(content, content, () => ({ origin: "local" as never, jsonlPath: "/p/s.jsonl" }), read);
  return { content, fold, read };
}

const hidden = (el: Element): boolean => el.classList.contains("proc-hidden");
const lines = (root: HTMLElement): HTMLElement[] => [...root.querySelectorAll<HTMLElement>(`.${PROC_LINE_CLASS}`)];

describe("按段折叠", () => {
  beforeEach(() => setProcessExpandedDefault(false));

  it("★ 用户 10-10：「工具 · 正文 · 工具 · 正文」⇒ 两段各一行，中间说的话露在两段之间（行插在那段正文后面），结尾照旧露着", async () => {
    const u1 = card("card-user", "u1");
    const g1 = card("card-steps", "a1");
    const mid = card("card-assistant", "a2");
    const g2 = card("card-steps", "a3");
    const end = card("card-assistant", "a4");
    const { content, fold: f } = rig([u1, g1, mid, g2, end], [
      { available: true, from: 0, end: 900, turns: [turn("u1", 0, { shown: ["a2", "a4"], folds: [seg("u1", { until: "a2", ids: ["a1"] }), seg("a2", { until: "a4", ids: ["a3"], parts: [{ text: "头", tone: "plain" }, { text: "工具 ×1", tone: "plain" }] })] })] },
    ]);
    await f.refresh();
    expect(lines(content)).toHaveLength(2);
    expect(u1.nextElementSibling?.classList.contains(PROC_LINE_CLASS)).toBe(true);
    expect(mid.nextElementSibling?.classList.contains(PROC_LINE_CLASS)).toBe(true);
    expect([g1, g2].map(hidden)).toEqual([true, true]);
    expect([u1, mid, end].map(hidden)).toEqual([false, false, false]);
    expect(lines(content)[1].textContent).toContain("工具 ×1");
    // 两段各自开合
    lines(content)[1].click();
    expect([hidden(g1), hidden(g2)]).toEqual([true, false]);
  });

  it("完成的轮：一段过程（交回条 · 后台任务 · 压缩 · 报错卡也收）收进一行，结尾与人说的常显；行上的字照后端写", async () => {
    const u1 = card("card-user", "u1");
    const a1 = card("card-assistant", "a1");
    const g1 = card("card-steps", "a2");
    const bar = card("card-speaker", "s1");
    const notice = card("card-notice", "n1");
    const compact = card("card-compact", "k1");
    const c1 = card("card-assistant", "a3");
    const u2 = card("card-user", "u2");
    const parts = [
      { text: "头", tone: "plain" as const },
      { text: "agent ×2", tone: "plain" as const },
      { text: "失败 ×1", tone: "fail" as const },
    ];
    const { content, fold } = rig([u1, a1, g1, bar, notice, compact, c1, u2], [
      { available: true, from: 0, end: 900, turns: [turn("u1", 0, { shown: ["a3"], folds: [seg("u1", { parts, until: "a3", ids: ["a1", "a2", "s1", "n1", "k1"] })] }), turn("u2", 500, { folds: [] })] },
    ]);
    await fold.refresh();
    expect(lines(content)).toHaveLength(1);
    expect(u1.nextElementSibling?.classList.contains(PROC_LINE_CLASS)).toBe(true);
    expect([a1, g1, bar, notice, compact].map(hidden)).toEqual([true, true, true, true, true]);
    expect([u1, c1, u2].map(hidden)).toEqual([false, false, false]);
    const line = lines(content)[0];
    expect(line.getAttribute("aria-expanded")).toBe("false");
    expect(line.querySelector(".proc-text")?.textContent).toBe(["头", "agent ×2", "失败 ×1"].join(copyText("kit.text.sep")));
    expect(line.querySelector(".proc-fails")?.textContent).toBe("失败 ×1");
    expect(line.querySelector(".proc-span")?.textContent).toBe("02:01–02:04 · 3m");
  });

  it("正在跑的那一轮尾巴那一段也折着：转圈 ＋「现在：…」；在等你 ⇒ 琥珀点；右端用时到现在", async () => {
    const g = card("card-steps", "a1");
    const live = { text: "现在：Grep x", tone: "now" as const };
    const { content, fold } = rig([card("card-user", "u1"), g], [
      { available: true, from: 0, end: 10, turns: [turn("u1", 0, { done: false, phase: "running", folds: [seg("u1", { ids: ["a1"], phase: "running", parts: [{ text: "头", tone: "plain" }, live], span: { text: "02:16 起 · {dur}", from: 0, to: null } })] })] },
      { available: true, from: 0, end: 10, turns: [turn("u1", 0, { done: false, phase: "awaiting", folds: [seg("u1", { ids: ["a1"], phase: "awaiting", parts: [{ text: "头", tone: "plain" }, { text: "等你批准：Bash x", tone: "need" }] })] })] },
    ]);
    await fold.refresh();
    expect(hidden(g)).toBe(true);
    const line = lines(content)[0];
    expect(line.dataset.phase).toBe("running");
    expect(line.querySelector(".proc-now")?.textContent).toBe("现在：Grep x");
    expect(line.querySelector('[aria-hidden="true"]')).not.toBeNull();
    await fold.refresh();
    expect(lines(content)[0].dataset.phase).toBe("awaiting");
    expect(lines(content)[0].querySelector(".proc-need")?.textContent).toBe("等你批准：Bash x");
    expect(fillDur({ text: "02:16 起 · {dur}", from: 1000, to: null }, 43_000)).toBe("02:16 起 · 42s");
    expect(fillDur({ text: "02:16", from: null, to: null }, 43_000)).toBe("02:16");
  });

  it("★ 哪张卡归哪段只照后端给的 ids 查：轮首与露着的那几条不另算边界（夹具里记成露着 / 轮首的那几张在 ids 里，也照收）；尾段收着的照收", async () => {
    const u1 = card("card-user", "u1");
    const a1 = card("card-steps", "a1");
    const x = card("card-assistant", "x1");
    const u9 = card("card-user", "u9");
    const e1 = card("card-assistant", "e1");
    const g = card("card-steps", "g1");
    const { content, fold } = rig([u1, a1, x, u9, e1, g], [
      { available: true, from: 0, end: 10, turns: [turn("u1", 0, { shown: ["x1", "e1"], folds: [seg("u1", { until: "e1", ids: ["a1", "x1", "u9"] }), seg("e1", { ids: ["g1"] })] }), turn("u9", 5, { folds: [] })] },
    ]);
    await fold.refresh();
    expect([a1, x, u9].map(hidden), "照 ids 收").toEqual([true, true, true]);
    expect(hidden(e1)).toBe(false);
    expect(hidden(g), "尾段").toBe(true);
    expect(lines(content)).toHaveLength(2);
  });

  it("后端不给段（folds 空：过程是空的 / 只有一条压缩摘要）⇒ 不出过程行、一张不折", async () => {
    const k = card("card-compact", "k1");
    const { content, fold } = rig([card("card-user", "u1"), k], [{ available: true, from: 0, end: 10, turns: [turn("u1", 0, { folds: [] })] }]);
    await fold.refresh();
    expect(lines(content)).toHaveLength(0);
    expect(hidden(k)).toBe(false);
  });

  it("手动展开的正在跑那一轮：跑完不收；收起的也不再自己展开", async () => {
    const a = card("card-assistant", "a1");
    const { content, fold } = rig([card("card-user", "u1"), a], [
      { available: true, from: 0, end: 10, turns: [turn("u1", 0, { done: false, phase: "running", folds: [seg("u1", { phase: "running", ids: ["a1"] })] })] },
      { available: true, from: 0, end: 20, turns: [turn("u1", 0, { folds: [seg("u1", { ids: ["a1"] })] })] },
    ]);
    await fold.refresh();
    lines(content)[0].click();
    expect(hidden(a)).toBe(false);
    await fold.refresh();
    expect(hidden(a)).toBe(false);
  });

  it("跳卡 / 查找落在折着的过程里（revealCard）：展开那一轮再滚；「几步」卡里的一步也找得到", async () => {
    const g = card("card-steps", "a1");
    const unit = document.createElement("div");
    unit.dataset.tool = "t2";
    g.appendChild(unit);
    const { content, fold } = rig([card("card-user", "u1"), g, card("card-assistant", "a3")], [
      { available: true, from: 0, end: 10, turns: [turn("u1", 0, { shown: ["a3"], folds: [seg("u1", { until: "a3", ids: ["a1"] })] })] },
    ]);
    Element.prototype.scrollIntoView = vi.fn();
    vi.stubGlobal("CSS", { escape: (x: string) => x });
    await fold.refresh();
    expect(hidden(g)).toBe(true);
    expect(revealCard(content, "a2", "t2")).toBe(unit);
    expect(hidden(g)).toBe(false);
    expect(lines(content)[0].getAttribute("aria-expanded")).toBe("true");
  });

  it("点「失败 ×N」：展开并滚到后端指的那一处（不按卡上的样子自己找）；点行别处 ＝ 开合", async () => {
    const ok = card("card-steps", "a1");
    const bad = card("card-steps", "a2");
    // 标了失败样子的那一张不是后端指的：后端指的是 a1 里调用 t1 画成的那一块。
    const step = document.createElement("div");
    step.className = "step-line";
    step.dataset.state = "failed";
    bad.appendChild(step);
    const block = document.createElement("div");
    block.dataset.tool = "t1";
    ok.appendChild(block);
    const parts = [
      { text: "头", tone: "plain" as const },
      { text: "失败 ×1", tone: "fail" as const },
    ];
    const firstFail = { uuid: "a1", tool: "t1", line: 1 };
    const { content, fold } = rig([card("card-user", "u1"), ok, bad], [{ available: true, from: 0, end: 10, turns: [turn("u1", 0, { folds: [seg("u1", { parts, firstFail, ids: ["a1", "a2"] })] })] }]);
    vi.stubGlobal("CSS", { escape: (x: string) => x });
    const scrolled = vi.fn();
    const wrong = vi.fn();
    block.scrollIntoView = scrolled;
    step.scrollIntoView = wrong;
    await fold.refresh();
    lines(content)[0].querySelector<HTMLElement>(".proc-fails")!.click();
    expect([hidden(ok), hidden(bad)]).toEqual([false, false]);
    expect(scrolled).toHaveBeenCalled();
    expect(wrong).not.toHaveBeenCalled();
    lines(content)[0].querySelector<HTMLElement>(".proc-fails")!.click();
    expect(hidden(bad)).toBe(false);
    lines(content)[0].click();
    expect(hidden(bad)).toBe(true);
  });

  it("点过程行：这一段就地展开 / 收起；Ctrl+O 换默认、各段单独记的作废", async () => {
    const a = card("card-assistant", "a1");
    const b = card("card-assistant", "b1");
    const { content, fold } = rig([card("card-user", "u1"), a, card("card-user", "u2"), b], [
      { available: true, from: 0, end: 10, turns: [turn("u1", 0, { folds: [seg("u1", { until: "u2", ids: ["a1"] })] }), turn("u2", 5, { folds: [seg("u2", { ids: ["b1"] })] })] },
    ]);
    await fold.refresh();
    lines(content)[0].click();
    expect([hidden(a), hidden(b)]).toEqual([false, true]);
    expect(lines(content)[0].getAttribute("aria-expanded")).toBe("true");
    fold.setDefault(true);
    expect([hidden(a), hidden(b)]).toEqual([false, false]);
    fold.setDefault(false);
    expect([hidden(a), hidden(b)]).toEqual([true, true]);
  });

  it("★ ESC 回退框与骨架没接上的占位露着、不归段；它们前后的卡照 ids 归段（不再「之后整段不折」）", async () => {
    const gap = document.createElement("div");
    gap.className = "stream-skeleton-gap";
    const after = card("card-assistant", "x1");
    const wrap = document.createElement("div");
    wrap.className = "branch-fold-wrap";
    const after2 = card("card-assistant", "x2");
    const p3 = card("card-assistant", "x3");
    const { fold } = rig([card("card-user", "u1"), gap, after, wrap, after2, card("card-user", "u3"), p3], [
      { available: true, from: 0, end: 10, turns: [turn("u1", 0, { folds: [seg("u1", { until: "u3", ids: ["x1", "x2"] })] }), turn("u3", 8, { folds: [seg("u3", { ids: ["x3"] })] })] },
    ]);
    await fold.refresh();
    expect([hidden(gap), hidden(wrap)]).toEqual([false, false]);
    expect([after, after2].map(hidden)).toEqual([true, true]);
    expect(after2.dataset.procOf).toBe("u1");
    expect(hidden(p3)).toBe(true);
  });

  it("★ 只拉了后半截 / after 收在回退框里（不在流里）：过程行插在那一段头一张在流里的卡前面，开头那几张归它", async () => {
    const a2 = card("card-steps", "a2");
    const a3 = card("card-steps", "a3");
    const e1 = card("card-assistant", "e1");
    const { content, fold } = rig([a2, a3, e1], [
      { available: true, from: 0, end: 10, turns: [turn("u1", 0, { shown: ["e1"], folds: [seg("u1", { until: "e1", ids: ["a1", "a2", "a3"] })] })] },
    ]);
    await fold.refresh();
    expect(lines(content)).toHaveLength(1);
    expect(content.firstElementChild?.classList.contains(PROC_LINE_CLASS)).toBe(true);
    expect([a2, a3, e1].map(hidden)).toEqual([true, true, false]);
    // after 收在回退框里（不是顶层）：行接在框后面、那一段头一张卡前面
    const wrap = document.createElement("div");
    wrap.className = "branch-fold-wrap";
    wrap.append(card("card-assistant", "e1"));
    const b1 = card("card-steps", "b1");
    const r2 = rig([card("card-user", "u1"), wrap, b1], [
      { available: true, from: 0, end: 10, turns: [turn("u1", 0, { shown: ["e1"], folds: [seg("e1", { ids: ["b1"] })] })] },
    ]);
    await r2.fold.refresh();
    expect(wrap.nextElementSibling?.classList.contains(PROC_LINE_CLASS)).toBe(true);
    expect(hidden(b1)).toBe(true);
  });

  it("一条记录画成几张顶层卡、它是某一段的 after：行只接在最后一张后面，重排不挪", async () => {
    const h1 = card("card-user", "u1");
    const h2 = card("card-user", "u1");
    const a1 = card("card-steps", "a1");
    const { content, fold } = rig([h1, h2, a1], [{ available: true, from: 0, end: 10, turns: [turn("u1", 0, { folds: [seg("u1", { ids: ["a1"] })] })] }]);
    await fold.refresh();
    const line = lines(content)[0];
    expect(h2.nextElementSibling).toBe(line);
    const moved = vi.spyOn(Element.prototype, "after");
    fold.apply();
    expect(moved).not.toHaveBeenCalled();
    moved.mockRestore();
  });

  it("★ 轮次比卡先到：一段的卡一张都还不在流里、after 也不在 ⇒ 不画那一行", async () => {
    const { content, fold } = rig([card("card-user", "u1"), card("card-assistant", "e1")], [
      { available: true, from: 0, end: 10, turns: [turn("u1", 0, { shown: ["e1"], folds: [seg("u1", { until: "e1", ids: ["a1"] })] }), turn("u9", 5, { folds: [seg("u9", { ids: ["b1"] })] })] },
    ]);
    await fold.refresh();
    expect(lines(content).map((l) => l.dataset.fold)).toEqual(["u1"]);
  });

  it("★ 没有 data-id 的元素：夹在同一段的两张卡之间 ⇒ 跟着那一段；在一段的尾巴后面（本机还没进记录的那一句）· 两段之间 ⇒ 露着", async () => {
    const plain = (): HTMLElement => card("card-note");
    const inside = plain();
    const cross = plain();
    const between = plain();
    const tail = plain();
    const { fold } = rig([card("card-user", "u1"), card("card-steps", "a1"), inside, card("card-steps", "a2"), cross, card("card-steps", "c1"), card("card-assistant", "e1"), between, card("card-steps", "b1"), tail], [
      { available: true, from: 0, end: 10, turns: [turn("u1", 0, { done: false, shown: ["e1"], folds: [seg("u1", { until: "e1", ids: ["a1", "a2"] }), seg("x9", { ids: ["c1"] }), seg("e1", { ids: ["b1"] })] })] },
    ]);
    await fold.refresh();
    expect([hidden(inside), hidden(cross), hidden(between), hidden(tail)], "两段成员直接相邻、夹着的也露着").toEqual([true, false, false, false]);
    expect(inside.dataset.procOf).toBe("u1");
  });

  it("骨架占位按后端给的行号认：整块落在某一段里 ⇒ 折着就藏（不物化）；里面夹着边界 ⇒ 露着；后面的卡照 ids 归段（那一段的 after 落在账本里还没建 ⇒ 先不画行）；展开 ⇒ 露出并叫骨架物化", async () => {
    const gapIn = document.createElement("div");
    gapIn.className = "stream-skeleton-gap";
    gapIn.dataset.skeletonLo = "3";
    gapIn.dataset.skeletonHi = "9";
    const after = card("card-assistant", "x1");
    const gapCross = document.createElement("div");
    gapCross.className = "stream-skeleton-gap";
    gapCross.dataset.skeletonLo = "12";
    gapCross.dataset.skeletonHi = "30";
    const tail = card("card-assistant", "x2");
    const content = document.createElement("div");
    content.append(card("card-user", "u1"), gapIn, after, card("card-assistant", "e1"), gapCross, tail);
    document.body.replaceChildren(content);
    const fill = vi.fn(() => 0);
    const seqs = new Map([["u1", 1], ["e1", 10], ["u2", 20]]);
    const read = vi.fn(async (): Promise<TurnsResult> => ({ available: true, from: 0, end: 10, turns: lined(seqs, [turn("u1", 0, { shown: ["e1"], folds: [seg("u1", { until: "e1", ids: ["x1"] })] }), turn("u2", 5, { folds: [seg("u2", { ids: ["x2"] })] })]) }));
    const fold = new TurnFold(content, content, () => ({ origin: "local" as never, jsonlPath: "/p/s.jsonl" }), read, () => ({ ledger: { base: 0, endSeq: 40 }, fillVisible: fill, setFolds: vi.fn() }));
    await fold.refresh();
    expect([hidden(gapIn), hidden(after)]).toEqual([true, true]);
    expect(gapIn.dataset.procOf).toBe("u1");
    expect([hidden(gapCross), hidden(tail)]).toEqual([false, true]);
    expect(tail.dataset.procOf).toBe("u2");
    expect(lines(content)).toHaveLength(1);
    lines(content)[0].click();
    expect(hidden(gapIn)).toBe(false);
    expect(fill).toHaveBeenCalled();
  });

  it("折着的段把它那几行（后端给的 after 之后到 until 之前 / until 是 null ⇒ 到账本尾）告诉骨架：按 0 高、不物化；每段的 after 多一条行高；结尾之后没有段 ⇒ 不折；展开 ⇒ 撤掉", async () => {
    const content = document.createElement("div");
    content.append(card("card-user", "u1"), card("card-assistant", "e1"), card("card-user", "u2"), card("card-user", "u3"));
    document.body.replaceChildren(content);
    const setFolds = vi.fn();
    const seqs = new Map([["u1", 1], ["e1", 10], ["u2", 12], ["u3", 30]]);
    const read = vi.fn(async (): Promise<TurnsResult> => ({
      available: true,
      from: 0,
      end: 10,
      turns: lined(seqs, [turn("u1", 0, { shown: ["e1"], folds: [seg("u1", { until: "e1" })] }), turn("u2", 5, { folds: [seg("u2", { until: "u3" })] }), turn("u3", 9, { folds: [] })]),
    }));
    const sk = { ledger: { base: 0, endSeq: 40 }, fillVisible: vi.fn(() => 0), setFolds };
    const fold = new TurnFold(content, content, () => ({ origin: "local" as never, jsonlPath: "/p/s.jsonl" }), read, () => sk);
    await fold.refresh();
    expect(setFolds).toHaveBeenLastCalledWith({ folded: [[2, 10], [13, 30]], lines: [1, 12], linePx: 40 });
    lines(content)[0].click();
    expect(setFolds.mock.lastCall?.[0].folded).toEqual([[13, 30]]);
  });

  it("卡后到（上翻补批 / 骨架物化）：DOM 一变就重排", async () => {
    const { content, fold } = rig([card("card-user", "u1")], [{ available: true, from: 0, end: 10, turns: [turn("u1", 0, { folds: [seg("u1", { ids: ["a9"] })] })] }]);
    await fold.refresh();
    const late = card("card-assistant", "a9");
    content.appendChild(late);
    await Promise.resolve();
    await new Promise((r) => setTimeout(r, 0));
    expect(hidden(late)).toBe(true);
  });

  it("重排不重画没变的过程行：卡后到只挪位置，行上的节点原样留着；字变了（又一轮工具）才重画", async () => {
    const { content, fold } = rig(
      [card("card-user", "u1"), card("card-assistant", "a1")],
      [
        { available: true, from: 0, end: 10, turns: [turn("u1", 0, { done: false })] },
        { available: true, from: 0, end: 12, turns: [turn("u1", 0, { done: false, folds: [seg("u1", { parts: [{ text: "头", tone: "plain" }, { text: "工具 ×3", tone: "plain" }] })] })] },
      ],
    );
    await fold.refresh();
    const line = lines(content)[0];
    const caret = line.firstChild;
    content.appendChild(card("card-assistant", "a9"));
    await new Promise((r) => setTimeout(r, 0));
    expect(line.firstChild).toBe(caret);
    await fold.refresh();
    expect(line.textContent).toContain("工具 ×3");
  });

  it("重排时归属没变的卡一个属性都不写（`data-proc-of` 有样式挂着：照写一遍 ＝ 每次卡进出流都让全部过程卡重算样式）", async () => {
    setProcessExpandedDefault(true);
    try {
      const { content, fold } = rig(
        [card("card-user", "u1"), card("card-assistant", "a1"), card("card-steps", "g1"), card("card-user", "u2"), card("card-assistant", "a2")],
        [{ available: true, from: 0, end: 10, turns: [turn("u1", 0, { folds: [seg("u1", { until: "u2", ids: ["a1", "g1"] })] }), turn("u2", 5, { folds: [seg("u2", { ids: ["a2", "a3"] })] })] }],
      );
      await fold.refresh();
      const written: string[] = [];
      const mo = new MutationObserver((rs) => {
        for (const r of rs) if (r.type === "attributes" && !(r.target as HTMLElement).classList.contains(PROC_LINE_CLASS)) written.push(`${(r.target as HTMLElement).dataset.id}:${r.attributeName}`);
      });
      mo.observe(content, { attributes: true, subtree: true });
      content.appendChild(card("card-assistant", "a3")); // 卡后到 ⇒ 重排
      await new Promise((r) => setTimeout(r, 0));
      mo.disconnect();
      expect(written.filter((w) => !w.startsWith("a3:")), "别的卡归属没变：不写").toEqual([]);
    } finally {
      setProcessExpandedDefault(false);
    }
  });

  it("展开的那几段量竖线高 / 收起行：先把要量的成块量完再写（量一下写一下 ＝ 每一轮都逼一次整页重排；Ctrl+O 全展开时几百轮）", async () => {
    setProcessExpandedDefault(true);
    const cards: HTMLElement[] = [];
    const turns: TurnRow[] = [];
    for (let k = 0; k < 4; k++) {
      cards.push(card("card-user", `u${k}`), card("card-assistant", `a${k}`), card("card-assistant", `b${k}`));
      turns.push(turn(`u${k}`, k, { folds: [seg(`u${k}`, { until: k < 3 ? `u${k + 1}` : null, ids: [`a${k}`, `b${k}`] })] }));
    }
    const { content, fold } = rig(cards, [{ available: true, from: 0, end: 10, turns }]);
    const log: string[] = [];
    // 过程行在 0、它那一轮的最后一张在 2000：每一轮都高过一屏（视口 800）⇒ 都要竖线、都要收起行
    const rect = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      log.push("read");
      const bottom = this.classList.contains(PROC_LINE_CLASS) ? 28 : 2000;
      return { top: bottom - 20, bottom, height: 20, left: 0, right: 100, width: 100, x: 0, y: 0, toJSON: () => ({}) } as DOMRect;
    });
    vi.spyOn(content, "clientHeight", "get").mockReturnValue(800);
    const after = vi.spyOn(Element.prototype, "after").mockImplementation(function (this: Element, ...nodes: (Node | string)[]) {
      log.push("write");
      this.parentNode?.insertBefore(nodes[0] as Node, this.nextSibling);
    });
    const height = Object.getOwnPropertyDescriptor(CSSStyleDeclaration.prototype, "height");
    Object.defineProperty(CSSStyleDeclaration.prototype, "height", {
      configurable: true,
      get: height?.get,
      set(this: CSSStyleDeclaration, v: string) {
        log.push("write");
        height?.set?.call(this, v);
      },
    });
    try {
      await fold.refresh();
      expect(lines(content).map((l) => l.querySelector<HTMLElement>(".proc-rule")?.style.height)).toEqual(["1972px", "1972px", "1972px", "1972px"]);
      expect(content.querySelectorAll(".proc-tail").length).toBe(4);
      // 量的那几下连成块：一块量完、写完；新插进去的收起行要再量一块 ⇒ 最多两块（逐轮量一下写一下 ＝ 轮数那么多块）
      const readRuns = log.filter((x, i) => x === "read" && log[i - 1] !== "read").length;
      expect(readRuns, log.join(" ")).toBeLessThanOrEqual(2);
    } finally {
      rect.mockRestore();
      after.mockRestore();
      if (height) Object.defineProperty(CSSStyleDeclaration.prototype, "height", height);
      setProcessExpandedDefault(false);
    }
  });

  it("骨架的行高只量一次（每次重排都量 ＝ 每次都逼整页同步布局）", async () => {
    const content = document.createElement("div");
    content.append(card("card-user", "u1"), card("card-assistant", "e1"), card("card-user", "u2"));
    document.body.replaceChildren(content);
    const setFolds = vi.fn();
    const seqs = new Map([["u1", 1], ["e1", 10], ["u2", 12]]);
    const read = vi.fn(async (): Promise<TurnsResult> => ({ available: true, from: 0, end: 10, turns: lined(seqs, [turn("u1", 0, { shown: ["e1"], folds: [seg("u1", { until: "e1" })] }), turn("u2", 5)]) }));
    const sk = { ledger: { base: 0, endSeq: 40 }, fillVisible: vi.fn(() => 0), setFolds };
    const fold = new TurnFold(content, content, () => ({ origin: "local" as never, jsonlPath: "/p/s.jsonl" }), read, () => sk);
    let reads = 0;
    const rect = vi.spyOn(HTMLElement.prototype, "getBoundingClientRect").mockImplementation(function (this: HTMLElement) {
      if (this.classList.contains(PROC_LINE_CLASS)) reads += 1;
      return { height: 28, width: 100, top: 0, bottom: 28, left: 0, right: 100, x: 0, y: 0, toJSON: () => ({}) } as DOMRect;
    });
    try {
      await fold.refresh();
      for (let k = 0; k < 5; k++) {
        content.appendChild(card("card-assistant", `late${k}`));
        await new Promise((r) => setTimeout(r, 0));
      }
      expect(setFolds.mock.calls.length, "首趟 ＋ 五张后到的卡各一趟").toBe(6);
      expect(setFolds.mock.lastCall?.[0].linePx).toBe(28);
      expect(reads).toBe(1);
    } finally {
      rect.mockRestore();
    }
  });

  it("续取：从还没收尾的那一轮的 at 起要，回来的整轮替换；续点不在了 ⇒ 从 0 重要", async () => {
    const { fold, read } = rig([], [
      { available: true, from: 0, end: 10, turns: [turn("u1", 0), turn("u2", 40, { done: false })] },
      { available: true, from: 40, end: 20, turns: [turn("u2", 40), turn("u3", 90, { done: false })] },
      { available: false, reason: "截断" },
      { available: true, from: 0, end: 5, turns: [turn("u1", 0)] },
    ]);
    await fold.refresh();
    await fold.refresh();
    expect(read.mock.calls.map((c) => c[2])).toEqual([0, 40]);
    expect(fold.all.map((t) => [t.uuid, t.done])).toEqual([
      ["u1", true],
      ["u2", true],
      ["u3", false],
    ]);
    await fold.refresh();
    expect(read.mock.calls.map((c) => c[2])).toEqual([0, 40, 90, 0]);
    expect(fold.all.map((t) => t.uuid)).toEqual(["u1"]);
  });

  it("正文后面又调了工具：正文照旧露着，后面那一段另起一行折（不再有「先不收」那一套）", async () => {
    const a = card("card-assistant", "a1");
    const g = card("card-steps", "a2");
    const { fold: f } = rig([card("card-user", "u1"), a, g], [
      { available: true, from: 0, end: 10, turns: [turn("u1", 0, { done: false, shown: ["a1"], folds: [] })] },
      { available: true, from: 0, end: 20, turns: [turn("u1", 0, { done: false, shown: ["a1"], folds: [seg("a1", { ids: ["a2"] })] })] },
    ]);
    await f.refresh();
    expect([hidden(a), hidden(g)]).toEqual([false, false]);
    await f.refresh();
    expect([hidden(a), hidden(g)]).toEqual([false, true]);
    expect(a.nextElementSibling?.classList.contains(PROC_LINE_CLASS)).toBe(true);
  });
});


describe("轮次刻度", () => {
  const box = (top: number, bottom: number) => ({ top, bottom, height: bottom - top }) as DOMRect;
  function railRig(n: number, waiting = false) {
    const turns = Array.from({ length: n }, (_, i) => turn(`u${i}`, i * 10, { line: i * 3, said: `第 ${i} 句`, reply: `回 ${i}` }));
    const content = document.createElement("div");
    const heads = turns.map((t, i) => {
      const el = card("card-user", t.uuid);
      el.getBoundingClientRect = () => box(i * 100 - 250, i * 100 - 200);
      return el;
    });
    content.append(...heads);
    const scroller = document.createElement("div");
    scroller.getBoundingClientRect = () => box(0, 400);
    Object.defineProperty(scroller, "clientWidth", { value: 1200 });
    const jump = vi.fn();
    const rail = new TurnRail(scroller, content, { turns: () => turns, waiting: () => waiting, jump });
    document.body.replaceChildren(content, rail.el);
    rail.render();
    return { rail, jump, ticks: () => [...rail.el.querySelectorAll<HTMLElement>(".turn-tick")] };
  }

  it("一轮一格；超过 60 轮相邻并格（悬停给范围）", () => {
    expect(railGroups(3)).toEqual([[0, 0], [1, 1], [2, 2]]);
    const g = railGroups(130);
    expect(g.length).toBeLessThanOrEqual(RAIL_MAX_TICKS);
    expect(g[0]).toEqual([0, 2]);
    expect(g[g.length - 1]).toEqual([129, 129]);
    expect(g.flatMap(([a, b]) => Array.from({ length: b - a + 1 }, (_, k) => a + k))).toEqual(Array.from({ length: 130 }, (_, i) => i));
  });

  it("当前那一轮：开头已过视口上沿的最后一轮；在等你 ⇒ 最后一格琥珀", () => {
    const { ticks } = railRig(5, true);
    // 开头在 -250 · -150 · -50 · 50 · 150 ⇒ 过上沿（8）的最后一个是第 3 轮（下标 2）
    expect(ticks().map((t) => t.dataset.viewport)).toEqual(["false", "false", "true", "false", "false"]);
    expect(ticks().map((t) => t.dataset.waiting)).toEqual(["false", "false", "false", "false", "true"]);
  });

  it("点一格 ⇒ 跳到那一轮开头；Alt+↑↓ 上 / 下一轮", () => {
    const { rail, jump, ticks } = railRig(5);
    ticks()[4].click();
    expect(jump).toHaveBeenLastCalledWith(expect.objectContaining({ uuid: "u4", line: 12 }));
    rail.step(1);
    expect(jump).toHaveBeenLastCalledWith(expect.objectContaining({ uuid: "u3", line: 9 }));
    rail.step(-1);
    expect(jump).toHaveBeenLastCalledWith(expect.objectContaining({ uuid: "u1", line: 3 }));
  });

  it("正文列 ≤ 900px 不出；没有轮不出", () => {
    const { rail } = railRig(0);
    expect(rail.el.hidden).toBe(true);
  });

  it("正文列 ≤ 900px 也不出", () => {
    const content = document.createElement("div");
    const scroller = document.createElement("div");
    Object.defineProperty(scroller, "clientWidth", { value: 900 });
    const rail = new TurnRail(scroller, content, { turns: () => [turn("u0", 0)], waiting: () => false, jump: () => {} });
    rail.render();
    expect(rail.el.hidden).toBe(true);
  });

  it("悬停卡在格子左侧、竖直居中；左边放不下翻到右侧", () => {
    const host = { left: 1240, right: 1248, top: 300, bottom: 303, width: 8, height: 3 } as DOMRect;
    expect(placeCardLeft(host, { width: 300, height: 80 }, { width: 1280, height: 800 })).toEqual({ left: 934, top: 261.5 });
    const edge = { left: 100, right: 108, top: 300, bottom: 303, width: 8, height: 3 } as DOMRect;
    expect(placeCardLeft(edge, { width: 300, height: 80 }, { width: 1280, height: 800 }).left).toBe(114);
  });
});

// 系统注入：旁注细条——开关关着不露、估高 0；不算任何人的邻居（不打散重试 · 后台通知的相邻合并）。
describe("系统注入的旁注细条", () => {
  const tool = (uuid: string, id: string) =>
    ({ agent: "claude", t: "reply", id: uuid, at: "2026-01-01T02:02:00.000Z", blocks: [{ type: "tool_use", id, name: "Read", input: {} }], autoReply: false, draw: "steps", human: false }) as never;
  const injected = (uuid: string, body?: string) =>
    ({ agent: "claude", t: "said", id: uuid, at: "2026-01-01T02:02:30.000Z", blocks: [{ type: "text", text: "x" }], who: { speaker: { kind: "system", ...(body ? { body } : {}) }, text: "" }, draw: body ? "strip" : "none", human: false }) as never;

  it("★ 有正文 ⇒ 一条隐藏的细条进流（带 uuid），按 seq 落在两次工具调用之间；没正文 ⇒ 什么都不放", () => {
    const content = document.createElement("div");
    const stream = { contentElement: content, insertNode: (el: HTMLElement, ref: HTMLElement | null) => content.insertBefore(el, ref) };
    const timeline = new RecordTimeline(stream as never);
    const sink: StreamSink = { timeline };
    const ctx = { parentPath: "/p/s.jsonl", origin: LOCAL, toolUseNames: new Map(), toolUseElements: new Map(), pendingToolResults: new Map() };
    const feed = (seq: number, record: never) => renderContentRecord({ session_id: "s", seq, record } as unknown as JsonlLinePayload, ctx, sink);
    feed(1, tool("a1", "t1"));
    feed(2, injected("m1", "注入词乙"));
    feed(3, tool("a2", "t2"));
    feed(4, injected("m2"));
    const kids = [...content.children] as HTMLElement[];
    expect(kids.map((k) => k.classList.contains("card-steps") ? "steps" : k.classList.contains("card-injected") ? "aside" : "?")).toEqual(["steps", "aside", "steps"]);
    expect(kids.map((k) => k.childElementCount)).toEqual([1, kids[1].childElementCount, 1]);
    expect([kids[1].getAttribute("data-id"), kids[1].querySelector(".injected-body")?.textContent]).toEqual(["m1", "注入词乙"]);
  });

  it("★ 估高跟着开关：关着 0、开着一条细条；它自成一类（照取回、照建细条）", () => {
    const f = { o: 0, n: 1, t: "said", dr: "strip", ch: 200, pl: 9 } as never;
    setInjectedShown(false);
    expect(estimateFromFacts(f)).toBe(0);
    setInjectedShown(true);
    expect(estimateFromFacts(f)).toBeGreaterThan(0);
    setInjectedShown(false);
  });
});

describe("续取只碰变了的那几轮（read8b，瓶颈 #5）", () => {
  it("几千轮之后又来一批新行：续取回来一轮 ⇒ 只摘、只记那一轮，不按全部轮重建；排版照新的那份", async () => {
    const n = 3000;
    const all = Array.from({ length: n }, (_, i) => turn(`t${i}`, i * 10, { done: i < n - 1, folds: [seg(`t${i}`, { until: i < n - 1 ? `t${i + 1}` : null })] }));
    const last = turn(`t${n - 1}`, (n - 1) * 10, { done: false, folds: [seg(`t${n - 1}`, { until: "tail-a" }), seg("tail-a", { until: null })] });
    const { content, fold } = rig([card("said", `t${n - 1}`), card("tool"), card("reply", "tail-a"), card("tool")], [
      { available: true, from: 0, end: n * 10, turns: all },
      { available: true, from: (n - 1) * 10, end: n * 10 + 5, turns: [last] },
    ]);
    await fold.refresh();
    const before = fold.indexed;
    await fold.refresh();
    expect(fold.indexed - before, "续取一次该只碰两下：摘掉旧的那一轮、记进新的那一轮").toBe(2);
    expect(fold.all.length).toBe(n);
    expect(fold.all[n - 1].folds.length, "新的那一轮没换进来").toBe(2);
    // 新来的那一段（after = tail-a）照新的那份排了过程行
    expect(content.querySelector(`[data-fold="tail-a"]`), "新的那一段没排过程行").not.toBeNull();
  });
});
