/**
 * 计划页大纲：按视口只画一截（行全量排、DOM 只画视口里那一截加上下各多画的几行）· 搜索去抖 · 圈记号的说明走委托。
 * 夹具是合成的中性节点；文案 mock 成键本身。
 */
import { readFileSync } from "node:fs";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("../../../../src/frontend/ui/copy-table", () => ({
  copyText: (k: string) => k,
}));

import { PlanView, SEARCH_DEBOUNCE_MS } from "../../../../src/frontend/ui/features/plan/views/plan.ts";
import { OUTLINE_BLOCK_ROW_PX, OUTLINE_GUESS_VIEW_PX, OUTLINE_OVERSCAN_ROWS, OUTLINE_ROW_PX, outlineWindow } from "../../../../src/frontend/ui/features/plan/views/plan-model.ts";
import type { PlanCell, PlanSlice } from "../../../../src/frontend/ui/features/plan/plan-reads.ts";

const cell = (id: string, extra: Partial<PlanCell> = {}): PlanCell =>
  ({
    id,
    title: `标题${id}`,
    kind: null,
    body: null,
    parent: null,
    children: [],
    edges: { to: [], with: [], after: [], replaces: [] },
    pointedBy: { to: [], with: [], after: [], replaces: [] },
    files: [],
    state: [],
    stateLine: null,
    evidencedBy: [],
    statusCode: null,
    undecided: false,
    look: "none",
    end: null,
    quiet: null,
    whyShort: null,
    sets: [],
    block: null,
    rootOf: null,
    owner: null,
    signer: null,
    covers: [],
    coveredBy: [],
    refs: { title: [], body: [] },
    returned: null,
    said: { trail: null, blockRoot: null },
    ...extra,
  }) as PlanCell;

/** `n` 个顶层格；`ring` ⇒ 头两格被规矩 R1 圈住。 */
const slice = (n: number, ring = false): PlanSlice => {
  const ids = Array.from({ length: n }, (_, i) => `A${i + 1}`);
  const cells = ids.map((id, i) => cell(id, ring && i < 2 ? { coveredBy: ["R1"] } : {}));
  if (ring) cells.push(cell("R1", { covers: ["A1", "A2"] }));
  const labels: Record<string, string> = Object.fromEntries(ids.map((id) => [id, `${id} 标题${id}`]));
  if (ring) labels.R1 = "R1 规矩·圈头两格";
  return {
    name: "ledger",
    kinds: [],
    top: ring ? [...ids, "R1"] : ids,
    blocks: [],
    unbuiltBlocks: [],
    needs: [],
    labels,
    cells,
    said: { strip: null, bare: null, readAt: "", top: "", root: "" },
  } as unknown as PlanSlice;
};

type Inner = {
  outline(s: PlanSlice): HTMLElement;
  build(): HTMLElement;
  renderBody(): void;
  searchInput: HTMLInputElement;
  query: string;
};
const view = (): Inner => new PlanView() as unknown as Inner;

const drawn = (box: HTMLElement): HTMLElement[] => [...box.querySelectorAll<HTMLElement>(".plan-row[data-cell]")];
const padPx = (box: HTMLElement): number =>
  [...box.querySelectorAll<HTMLElement>("[data-pad]")].reduce((s, p) => s + Number.parseFloat(p.style.height || "0"), 0);

afterEach(() => {
  vi.useRealTimers();
  document.body.replaceChildren();
});

const even = (n: number): number[] => Array.from({ length: n }, () => OUTLINE_ROW_PX);

describe("outlineWindow：画哪一截", () => {
  it("在顶上 ⇒ 从第 0 行起，往下画到视口底再多画几行", () => {
    const w = outlineWindow(even(1000), 0, 300);
    expect(w.from).toBe(0);
    expect(w.to).toBe(Math.ceil(300 / OUTLINE_ROW_PX) + OUTLINE_OVERSCAN_ROWS);
    expect(w.before).toBe(0);
    expect(w.after).toBe((1000 - w.to) * OUTLINE_ROW_PX);
  });

  it("滚到中间 ⇒ 上下各多画几行，占位补齐其余", () => {
    const top = 500 * OUTLINE_ROW_PX;
    const w = outlineWindow(even(1000), top, 300);
    expect(w.from).toBe(500 - OUTLINE_OVERSCAN_ROWS);
    expect(w.to).toBe(500 + Math.ceil(300 / OUTLINE_ROW_PX) + OUTLINE_OVERSCAN_ROWS);
    expect(w.before + (w.to - w.from) * OUTLINE_ROW_PX + w.after).toBe(1000 * OUTLINE_ROW_PX);
  });

  it("滚到底（含滚过头）⇒ 画到最后一行，底下不占位", () => {
    const w = outlineWindow(even(1000), 10_000_000, 300);
    expect(w.to).toBe(1000);
    expect(w.after).toBe(0);
    expect(w.from).toBe(1000 - OUTLINE_OVERSCAN_ROWS);
  });

  it("不足一屏 ⇒ 全画、不占位", () => {
    expect(outlineWindow(even(5), 0, 300)).toEqual({ from: 0, to: 5, before: 0, after: 0 });
  });

  it("量不出视口高（还没挂上 · 测试环境）⇒ 照估的那个高", () => {
    expect(outlineWindow(even(1000), 0, 0)).toEqual(outlineWindow(even(1000), 0, OUTLINE_GUESS_VIEW_PX));
  });

  it("行高不一（块根那一行高一截）⇒ 照各行的高累：占位是没画的那几行高的和，滚到的那一行算得准", () => {
    // 前 100 行每隔一行是块根：前 100 行的高 ＝ 50 × 块根高 ＋ 50 × 普通行高。
    const hs = Array.from({ length: 1000 }, (_, i) => (i < 100 && i % 2 === 0 ? OUTLINE_BLOCK_ROW_PX : OUTLINE_ROW_PX));
    const top100 = 50 * OUTLINE_BLOCK_ROW_PX + 50 * OUTLINE_ROW_PX;
    const w = outlineWindow(hs, top100, 300);
    expect(w.from).toBe(100 - OUTLINE_OVERSCAN_ROWS);
    expect(w.before).toBe(hs.slice(0, w.from).reduce((a, b) => a + b, 0));
    expect(w.after).toBe(hs.slice(w.to).reduce((a, b) => a + b, 0));
    expect(w.before + hs.slice(w.from, w.to).reduce((a, b) => a + b, 0) + w.after).toBe(hs.reduce((a, b) => a + b, 0));
  });

  it("行高与样式表一致：.pvRow 与块根那一行 .pvRow[data-block=\"true\"]", () => {
    const css = readFileSync("src/frontend/ui/features/plan/views/plan.module.css", "utf8");
    const heightOf = (sel: RegExp): string | undefined => /(?:^|[;\s])height:\s*(\d+)px/.exec(sel.exec(css)?.[1] ?? "")?.[1];
    expect(heightOf(/\.pvRow\s*\{([^}]*)\}/)).toBe(String(OUTLINE_ROW_PX));
    expect(heightOf(/\.pvRow\[data-block="true"\]\s*\{([^}]*)\}/)).toBe(String(OUTLINE_BLOCK_ROW_PX));
  });
});

describe("大纲只画一截", () => {
  it("两千行 ⇒ 画出的行数有上限，占位与画出的行合起来是整列的高", () => {
    const box = view().outline(slice(2000));
    const rows = drawn(box);
    expect(rows.length).toBeLessThanOrEqual(Math.ceil(OUTLINE_GUESS_VIEW_PX / OUTLINE_ROW_PX) + 2 * OUTLINE_OVERSCAN_ROWS);
    expect(rows.length).toBeGreaterThan(0);
    expect(rows[0].dataset.cell).toBe("A1");
    expect(padPx(box) + rows.length * OUTLINE_ROW_PX).toBe(2000 * OUTLINE_ROW_PX);
  });

  it("滚到中间 ⇒ 换成那一截", () => {
    const box = view().outline(slice(2000));
    document.body.appendChild(box);
    Object.defineProperty(box, "scrollTop", { value: 1000 * OUTLINE_ROW_PX, configurable: true });
    box.dispatchEvent(new Event("scroll"));
    const rows = drawn(box);
    const ids = rows.map((r) => Number(r.dataset.cell!.slice(1)));
    expect(Math.min(...ids)).toBeGreaterThan(900);
    expect(Math.min(...ids)).toBeLessThanOrEqual(1000);
    expect(padPx(box) + rows.length * OUTLINE_ROW_PX).toBe(2000 * OUTLINE_ROW_PX);
  });
});

describe("圈记号的说明走委托", () => {
  it("记号不带 title、带规矩编号；悬停出那条规矩的标签", () => {
    vi.useFakeTimers();
    const box = view().outline(slice(3, true));
    document.body.appendChild(box);
    const marks = [...box.querySelectorAll<HTMLElement>("[data-rule]")];
    expect(marks.length).toBeGreaterThan(0);
    for (const m of marks) {
      expect(m.hasAttribute("title")).toBe(false);
      expect(m.dataset.rule).toBe("R1");
    }
    marks[0].dispatchEvent(new MouseEvent("mouseover", { bubbles: true }));
    vi.advanceTimersByTime(2000);
    expect(document.body.textContent).toContain("R1 规矩·圈头两格");
  });
});

describe("大纲搜索去抖", () => {
  const typed = (): { v: Inner; body: ReturnType<typeof vi.fn> } => {
    vi.useFakeTimers();
    const v = view();
    v.build();
    const body = vi.fn();
    v.renderBody = body;
    return { v, body };
  };
  const type = (v: Inner, s: string): void => {
    v.searchInput.value = s;
    v.searchInput.dispatchEvent(new Event("input"));
  };

  it("连敲几个字 ⇒ 停够之前不排，停够之后照最后那一串排一次", () => {
    const { v, body } = typed();
    type(v, "A");
    type(v, "A1");
    type(v, "A12");
    vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS - 1);
    expect(body).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(body).toHaveBeenCalledTimes(1);
    expect(v.query).toBe("A12");
  });

  it("回车当场排", () => {
    const { v, body } = typed();
    type(v, "A1");
    v.searchInput.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter" }));
    expect(body).toHaveBeenCalledTimes(1);
    expect(v.query).toBe("A1");
    vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS * 2);
    expect(body).toHaveBeenCalledTimes(1);
  });

  it("Esc 清掉搜索框 ⇒ 没到点的那一次撤掉", () => {
    const { v, body } = typed();
    type(v, "A1");
    (v as unknown as { handleEsc(): boolean }).handleEsc();
    vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS * 2);
    expect(body).not.toHaveBeenCalled();
    expect(v.query).toBe("");
  });

  it("清空当场排", () => {
    const { v, body } = typed();
    type(v, "A1");
    type(v, "");
    expect(body).toHaveBeenCalledTimes(1);
    expect(v.query).toBe("");
    vi.advanceTimersByTime(SEARCH_DEBOUNCE_MS * 2);
    expect(body).toHaveBeenCalledTimes(1);
  });
});
