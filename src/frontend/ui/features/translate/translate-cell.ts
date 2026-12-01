/**
 * 卡上译文那一格怎么摆（纯函数 ＋ 段尾那一颗）：一块正文照各段此刻的样子（后端写好的格）拼出要排的树与段尾那一样。
 * - 有一段 `ready` ⇒ 那几段换成译文，段尾一颗「看原文」；点了换回原文、按钮变「看译文」，只换这一块（切到哪是这扇窗自己的「在看什么」）。
 * - 都没好、有在译的 ⇒ 原文照摆，段尾那一句是后端写好的（「生成中」）；有没译成的 ⇒ 原文照摆，段尾「翻译失败 · 原因」（也是后端写好的）。
 * - `same` · 没有那一格 ⇒ 原文，不带按钮。
 */
import type { Doc } from "../../generated/sessions/Doc";
import type { MdBlock } from "../../generated/sessions/MdBlock";
import type { RecordCell } from "../../generated/sessions/RecordCell";
import type { CellState } from "../../generated/translate/CellState";
import type { TranslateCell } from "../../generated/translate/TranslateCell";
import { copyText } from "../../copy-table";
import { button } from "../../kit/button";
import { tag } from "../../kit/badge";

/** 一行上 translate 附的那几格（别的插件的格不看）。 */
export function translateCells(cells: readonly RecordCell[]): TranslateCell[] {
  return cells.flatMap((c) => (c.plugin === "translate" ? c.cells : []));
}

/** 一段的键：记录 id · 第几个正文块 · 第几段。 */
export function segKey(id: string, block: number, seg: number): string {
  return `${id}\u0000${block}\u0000${seg}`;
}

/** 一格的键（段只有正文那一种）。 */
export function cellKey(c: TranslateCell): string | null {
  return c.at.t === "prose" ? segKey(c.id, c.at.b, c.at.s) : null;
}

/** 一块正文分几段（同后端照 `Doc.segs` 认段那一数）。 */
export function segCount(doc: Doc): number {
  return doc.segs.length + 1;
}

/** 第 `s` 段的顶层块。 */
function segBlocks(doc: Doc, s: number): MdBlock[] {
  const start = s === 0 ? 0 : doc.segs[s - 1];
  const end = s < doc.segs.length ? doc.segs[s] : doc.blocks.length;
  return doc.blocks.slice(start, end);
}

/** 这一块此刻的样子：`ready` ⇒ 段尾一颗「看原文 / 看译文」；否则 `note` 是段尾那一句（后端写好的「生成中」·「失败 · 原因」），`warn` ⇒ 是没译成那一句。 */
export interface Composed {
  doc: Doc;
  ready: boolean;
  note: string | null;
  warn: boolean;
}

/** 照各段此刻的样子拼：`original` ⇒ 有译文也照原文排（按钮照旧在）。在译的那一句排在没译成前头。 */
export function compose(doc: Doc, stateOf: (s: number) => CellState | undefined, original: boolean): Composed {
  const blocks: MdBlock[] = [];
  const segs: number[] = [];
  let ready = false;
  let pending: string | null = null;
  let failed: string | null = null;
  for (let s = 0; s < segCount(doc); s++) {
    if (s > 0) segs.push(blocks.length);
    const st = stateOf(s);
    if (st?.t === "ready" && st.alt.t === "prose") {
      ready = true;
      blocks.push(...(original ? segBlocks(doc, s) : st.alt.blocks));
      continue;
    }
    if (st?.t === "pending") pending ??= st.note;
    if (st?.t === "failed") failed ??= st.note;
    blocks.push(...segBlocks(doc, s));
  }
  const note = ready ? null : (pending ?? failed);
  return { doc: ready && !original ? { blocks, segs } : doc, ready, note, warn: !ready && pending === null && failed !== null };
}

/** 段尾那一样（没有 ⇒ `undefined`）：`toggle` 是「看原文 / 看译文」那一颗点了做什么。 */
export function tailOf(c: Composed, original: boolean, toggle: () => void): HTMLElement | undefined {
  if (c.ready) {
    const label = original ? copyText("translate.cell.translated") : copyText("translate.cell.original");
    return button({ label, kind: "ghost", size: "compact", onClick: toggle });
  }
  if (c.note === null) return undefined;
  const t = tag(c.note);
  if (c.warn) t.dataset.tone = "warn";
  return t;
}
