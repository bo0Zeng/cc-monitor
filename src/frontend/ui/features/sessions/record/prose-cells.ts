/**
 * 卡上的格口（扩展点 `record_cells` 的界面那一侧）：回复正文块建好时，把（那条会话 · 那条记录 · 第几个正文块 · 树 ·
 * 那一行上插件附的格 · 换这一块的口）交给登了的那几个插件；插件交回要排的树（或不换）。会话这一侧不认格里是什么、不认插件。
 */
import type { Doc } from "../../../generated/sessions/Doc";
import type { RecordCell } from "../../../generated/sessions/RecordCell";
import type { Machine } from "../../../ipc/origin";

/** 一行在会话里的那几样（建卡那一路给：读记录的行带格，实时行不带）。 */
export interface ProseRow {
  readonly sid: string;
  readonly cells: readonly RecordCell[];
}

/** 一块正文交给插件的那一份。 */
export interface ProseSlot {
  readonly origin: Machine;
  readonly sid: string;
  readonly recordId: string;
  /** 第几个内容块（记录里 `blocks` 的下标，同后端认段那一数）。 */
  readonly block: number;
  /** 原文那棵树。 */
  readonly doc: Doc;
  readonly cells: readonly RecordCell[];
  /** 这一块的元素（插件盯它露没露出来）。 */
  readonly el: HTMLElement;
  /** 换这一块：照 `doc` 重排，`tail` 接在末尾（段尾那一颗 · 一行状态）；`doc` 给原文那棵就是换回原文。 */
  show(doc: Doc, tail?: HTMLElement): void;
}

type Hook = (slot: ProseSlot) => void;

const hooks: Hook[] = [];

/** 插件登一个（主窗接线时登一次）。 */
export function onProse(fn: Hook): void {
  hooks.push(fn);
}

/** 正文块建好了（卡片那一侧调）：交给登了的每一个。 */
export function proseBuilt(slot: ProseSlot): void {
  for (const fn of hooks) fn(slot);
}

/** 照一棵新树重排这一块；`decorate` 在每排出一段之后调（后来点开的那几段也交它）。 */
export type Remount = (doc: Doc, decorate: (root: HTMLElement) => void) => void;

/**
 * 认编号那一格：正文里提到的编号由登它的插件认、挂标题（会话这一侧不认编号）。最多一个登；没登 ⇒ 不认。
 * - `said`：人说的话那一块，照 `text` 用 `render` 排的；
 * - `reply`：回复正文那一块，照 `doc` 排的；认出来 ⇒ `remount` 照标过的树重排；
 * - `mounted`：一张卡挂进流（卡里记过的块攒一批问）。
 */
export interface RefsCell {
  said(el: HTMLElement, text: string, render: (text: string) => string): void;
  reply(el: HTMLElement, doc: Doc, remount: Remount): void;
  mounted(card: HTMLElement, origin: Machine, sid: string): void;
}

let refs: RefsCell | null = null;

/** 插件登那一格（各窗接线时登一次；再登 ⇒ 换掉）。 */
export function onRefs(cell: RefsCell): void {
  refs = cell;
}

/** 登了的那一格；没登 ⇒ `null`（不认编号）。 */
export function refsCell(): RefsCell | null {
  return refs;
}
