/**
 * 〔拆 `tabs.ts` ④〕**栏上的行与落点** —— 全是纯函数，判据直接打在它们身上。
 *
 * 零 DOM、零 IPC：量尺寸（`getBoundingClientRect`）与挂监听是 `tab-bar-drag.ts` 的事。
 * 栏摆成什么样只照本机后端 `groups-read` 回包的 `bar`（`face_core::bar::lay` 摆好、平铺的行：先后 · 缩进 · 画在哪一组）；
 * 这里只把它连同这扇窗收着的组换成栏上的行（[`layRows`]），再把指针落点 · 键盘挪位算成交给后端的那一句意图（`BarTo`）。
 * 落下后的先后 · 组怎么变都由后端 `face_core::bar::plan` 算，这里不算、不先改。
 *
 * `BarTo` 只点得出某一层里的标签（`before` · `after`）、某组末尾（`into`）与顶层末尾（`top`）：
 * 一层里头一项是组、前面没有标签的那一处（「这一组前面」）说不出 ⇒ 没有落点（`null`），不画线、松手不交。
 */
import type { BarRow as BarLine } from "../../generated/sessions/BarRow";
import type { BarTo } from "../../generated/sessions/BarTo";
import type { TabGroup } from "./tab-bar-prefs";

/** 隐藏组（组的账里 `kind = hidden` 那一组）：栏里排在最后、整组不挪；出口照它换画法，不判 id。 */
export const isHiddenKind = (c: TabGroup | undefined): boolean => c?.kind === "hidden";
/** 组表里 `gid` 那一组是不是隐藏组。 */
export const isHiddenIn = (cols: readonly TabGroup[], gid: string): boolean => isHiddenKind(cols.find((c) => c.id === gid));

/** 停留多久才算「压住」（建组 · 整组拖进组）。只在一行的中间一半攒。 */
export const DWELL_MS = 400;
/** 停留期间允许的抖动；超过就清零重计。 */
export const DWELL_MOVE_PX = 4;
/** 指针移动超过这么多才算「拖」，否则是点击。 */
export const DRAG_THRESHOLD_PX = 4;

/** 组头那一行。`parent` ＝ 它画在哪一组里（顶层 ⇒ `null`）；`collapsed` ＝ 这扇窗收着它；`tucked` ＝ 藏在收着的组里，不显示；`hiddenKind` ＝ 它是隐藏组（恒在最后）。 */
export type HeadRow = { kind: "head"; gid: string; indent: number; parent: string | null; collapsed?: true; tucked?: true; hiddenKind?: true };
/** 标签页那一行。`gid` ＝ 画在哪一组底下（直属；顶层 ⇒ `null`）。 */
export type TabRow = { kind: "tab"; sid: string; origin: string; gid: string | null; indent: number; tucked?: true };
/** 栏里的一行。 */
export type Row = HeadRow | TabRow;

/** 这扇窗开着、`bar` 里还没有的一个标签页。 */
export type OpenTab = { sid: string; origin: string };

/** 第 `i` 行（组头）的子树到哪一行为止（不含）：其后缩进比它深的那一串。标签 ⇒ `i + 1`。 */
export function subtreeEnd(rows: readonly Row[], i: number): number {
  const r = rows[i];
  if (r === undefined || r.kind === "tab") return i + 1;
  let j = i + 1;
  while (j < rows.length && rows[j].indent > r.indent) j += 1;
  return j;
}

/**
 * 栏里从上到下的行：照 `bar` 的先后与缩进；`bar` 里的标签这扇窗没开着（关着 · 撤销期里）⇒ 不画，组里因此一条都不剩 ⇒ 组头也不画。
 * `extra` ＝ 这扇窗开着、`bar` 里还没有的（刚起的会话等下一份 `bar`）⇒ 排在顶层最后、隐藏组（`hiddenGid`）之前。
 * 还没读到过 `bar`（`null`：组的账没到 · 撕离出来的查看窗）⇒ 只有 `extra`，照给的先后。
 * 收着的组（`collapsed`）里的组头与标签都标 `tucked`。
 */
export function layRows(
  bar: readonly BarLine[] | null,
  open: (sid: string) => boolean,
  extra: readonly OpenTab[],
  collapsed: ReadonlySet<string>,
  hiddenGid: string | null = null,
): Row[] {
  const rows: Row[] = [];
  const stack: HeadRow[] = [];
  for (const line of bar ?? []) {
    stack.length = Math.min(stack.length, line.indent);
    const parent = stack.length > 0 ? stack[stack.length - 1] : null;
    const tucked = stack.some((h) => h.collapsed === true);
    if (line.is === "group") {
      const head: HeadRow = { kind: "head", gid: line.id, indent: line.indent, parent: parent?.gid ?? null };
      if (collapsed.has(line.id)) head.collapsed = true;
      if (line.id === hiddenGid) head.hiddenKind = true;
      if (tucked) head.tucked = true;
      stack.push(head);
      rows.push(head);
      continue;
    }
    if (!open(line.sid)) continue;
    const tab: TabRow = { kind: "tab", sid: line.sid, origin: line.origin, gid: line.group ?? null, indent: line.indent };
    if (tucked) tab.tucked = true;
    rows.push(tab);
  }
  // 组里一条标签都不剩（都关着）⇒ 组头不画（子组空了，父组可能跟着空：子树里一条标签都没有就摘）。
  const kept = rows.filter((r, i) => r.kind === "tab" || rows.slice(i + 1, subtreeEnd(rows, i)).some((x) => x.kind === "tab"));
  if (extra.length === 0) return kept;
  const tail: Row[] = extra.map((t) => ({ kind: "tab", sid: t.sid, origin: t.origin, gid: null, indent: 0 }));
  const at = hiddenGid === null ? -1 : kept.findIndex((r) => r.kind === "head" && r.gid === hiddenGid);
  const cut = at >= 0 ? at : kept.length;
  return [...kept.slice(0, cut), ...tail, ...kept.slice(cut)];
}

/** 一行在纵轴上占的那一段（收着的组里的量出来高 0，不参与落点）。判据直接喂这个，不必先造真布局。 */
export type RowRect = Row & { top: number; height: number };

/** 拖的是什么：几个标签页（照栏里的先后）· 整个一组（`parent` ＝ 它此刻在哪一组里；`into` ＝ 它此刻能嵌进的那几组；`nest` ＝ 能不能嵌进别的组；`top` ＝ 能不能挪到顶层，组的账给了 `can.top` 且能才有）。 */
export type Dragged = { kind: "tabs"; sids: readonly string[] } | { kind: "group"; gid: string; parent: string | null; into: readonly string[]; nest: boolean; top?: true };

/** 一行的键（停留攒在谁身上）：标签页 ⇒ sid；组头 ⇒ 带前缀的组 id（组 id 与 sid 不同源）。 */
export const rowKey = (r: Row): string => (r.kind === "tab" ? r.sid : `\u0000g:${r.gid}`);

const item = (r: TabRow): { machine: string; sid: string } => ({ machine: r.origin, sid: r.sid });

/** 组 `gid` 那一行的下标；没有 ⇒ -1。 */
const headAt = (rows: readonly Row[], gid: string): number => rows.findIndex((r) => r.kind === "head" && r.gid === gid);

/**
 * 「这一组前面」（同它一层）：它前面紧挨的那一项是标签 ⇒ 那一条之后；是别的组 · 它是那一层头一项 ⇒ 说不出（`null`）。
 */
export function beforeGroup(rows: readonly Row[], i: number): BarTo | null {
  const h = rows[i];
  for (let j = i - 1; j >= 0; j -= 1) {
    const r = rows[j];
    if (r.indent < h.indent) return null;
    if (r.indent === h.indent) return r.kind === "tab" ? { is: "after", item: item(r) } : null;
  }
  return null;
}

/**
 * 「这一组后面」（同它一层）：它后面紧挨的那一项是标签 ⇒ 那一条之前；是别的组 ⇒ 说不出（`null`）；
 * 那一层后面没有了（隐藏组不算：它恒在最后）⇒ 那一层末尾（顶层 ⇒ `top`；不然进它父组末尾）。
 */
export function afterGroup(rows: readonly Row[], i: number): BarTo | null {
  const h = rows[i] as HeadRow;
  const r = rows[subtreeEnd(rows, i)];
  if (r !== undefined && r.indent === h.indent) {
    if (r.kind === "tab") return { is: "before", item: item(r) };
    if (r.hiddenKind !== true) return null;
  }
  return h.parent === null ? { is: "top" } : { is: "into", group: h.parent };
}

/** 进这一组、排最前：它直属的头一条之前；直属一条都没有（只有子组）⇒ 它末尾。 */
function firstIn(rows: readonly Row[], i: number): BarTo {
  const h = rows[i] as HeadRow;
  for (let j = i + 1; j < subtreeEnd(rows, i); j += 1) {
    const r = rows[j];
    if (r.kind === "tab" && r.indent === h.indent + 1) return { is: "before", item: item(r) };
  }
  return { is: "into", group: h.gid };
}

/** 落到 `to` 之后画在哪一组里（顶层 ⇒ `null`）。 */
export function containerOf(rows: readonly Row[], to: BarTo): string | null {
  if (to.is === "top") return null;
  if (to.is === "into") return to.group;
  const sid = to.item.sid;
  const r = rows.find((x): x is TabRow => x.kind === "tab" && x.sid === sid && x.origin === to.item.machine);
  return r?.gid ?? null;
}

/** 组 `gid` 的子树里有哪几组（连它自己）。 */
function subtreeGroups(rows: readonly Row[], gid: string): Set<string> {
  const i = headAt(rows, gid);
  const out = new Set<string>([gid]);
  if (i < 0) return out;
  for (let j = i + 1; j < subtreeEnd(rows, i); j += 1) {
    const r = rows[j];
    if (r.kind === "head") out.add(r.gid);
  }
  return out;
}

/** 这一次落点交不交得出去：拖整组 ⇒ 不在自己子树上，还在原来那一层（换位）或能挪层、落到的那一层是顶层或 `into` 里的组；拖标签 ⇒ 不落在拖着的那几条自己身上。 */
function accept(rows: readonly Row[], what: Dragged, to: BarTo | null): BarTo | null {
  if (to === null) return null;
  if (what.kind === "tabs") {
    if (to.is === "before" || to.is === "after" || to.is === "onto") return what.sids.includes(to.item.sid) ? null : to;
    return to;
  }
  if (to.is === "onto") return null;
  const c = containerOf(rows, to);
  if (c !== null && subtreeGroups(rows, what.gid).has(c)) return null;
  // 还在原来那一层 ⇒ 只是换位，不挪层（不看 `can.nest`）。
  if (c === what.parent) return to;
  if (c === null) return what.top ? to : null;
  return what.nest && what.into.includes(c) ? to : null;
}

const inRow = (r: RowRect, y: number): boolean => y >= r.top && y < r.top + r.height;
const visible = (rows: readonly RowRect[]): RowRect[] => rows.filter((r) => r.height > 0).sort((a, b) => a.top - b.top);

/**
 * 停留能攒在谁身上（键，[`rowKey`]）：指针在一行的中间一半里 ⇒ 那一行；别处 ⇒ `null`。
 * 拖标签 ⇒ 只认没被拖的标签、不在隐藏组里（隐藏组里不起新组）；拖整组 ⇒ 只认 `into` 里那几组的组头。
 */
export function dwellCandidate(rows: readonly RowRect[], y: number, what: Dragged, hiddenGid: string | null): string | null {
  for (const r of visible(rows)) {
    if (!inRow(r, y)) continue;
    const q = (y - r.top) / r.height;
    if (q < 0.25 || q >= 0.75) return null;
    if (what.kind === "tabs") return r.kind === "tab" && !what.sids.includes(r.sid) && (hiddenGid === null || r.gid !== hiddenGid) ? r.sid : null;
    return r.kind === "head" && (r.gid === what.parent || (what.nest && what.into.includes(r.gid))) ? rowKey(r) : null;
  }
  return null;
}

/**
 * 落点（三段的唯一判定处）：标签页上 1/2 ⇒ 它前面 · 下 1/2 ⇒ 它后面 · 中间一半停够 ⇒ 落在它身上（两条起一个新组）；
 * 组头：收着 ⇒ 进它末尾；上 1/3 ⇒ 这一组前面、组外；下 2/3 ⇒ 进它排最前；拖整组停够 ⇒ 进它末尾。
 * 行间的空（组下沿那 6px）⇒ 上一行那一组后面、组外；最后一行以下 ⇒ 顶层末尾。交不出去的 ⇒ `null`。
 *
 * @param dwellArmed 停留已经攒满的那一行（[`rowKey`]；`null` ＝ 还没满）。攒满由计时器判；「指针还在它中段」在这里再判一次，两个来源都同意才算。
 */
export function pickDrop(rows: readonly RowRect[], y: number, what: Dragged, dwellArmed: string | null): BarTo | null {
  const sorted = visible(rows);
  if (sorted.length === 0) return accept(rows, what, { is: "top" });
  const at = (r: Row): number => rows.indexOf(r as RowRect);
  const row = sorted.find((r) => inRow(r, y)) ?? (y < sorted[0].top ? sorted[0] : null);
  if (row === null) {
    const prev = [...sorted].reverse().find((r) => r.top + r.height <= y);
    const last = sorted[sorted.length - 1];
    if (!prev || prev === last) return accept(rows, what, { is: "top" });
    if (prev.kind === "tab") {
      if (prev.gid === null) return accept(rows, what, { is: "after", item: item(prev) });
      const h = headAt(rows, prev.gid);
      return accept(rows, what, h < 0 ? { is: "after", item: item(prev) } : afterGroup(rows, h));
    }
    return accept(rows, what, afterGroup(rows, at(prev)));
  }
  const q = Math.max(0, (y - row.top) / row.height);
  const mid = q >= 0.25 && q < 0.75 && dwellArmed === rowKey(row);
  if (row.kind === "tab") {
    if (mid && what.kind === "tabs") return accept(rows, what, { is: "onto", item: item(row) });
    return accept(rows, what, { is: q < 0.5 ? "before" : "after", item: item(row) });
  }
  const i = at(row);
  if (mid && what.kind === "group") return accept(rows, what, { is: "into", group: row.gid });
  if (row.collapsed) return accept(rows, what, what.kind === "group" ? (q < 0.5 ? beforeGroup(rows, i) : afterGroup(rows, i)) : { is: "into", group: row.gid });
  if (q < 1 / 3) return accept(rows, what, beforeGroup(rows, i));
  return accept(rows, what, firstIn(rows, i));
}

// ===== 键盘挪位（焦点在栏里：`Alt+↑↓` · `Alt+←` · `Alt+→`）：按看到的行（收着的组里的不算）算成同一句意图 =====

/** 看得见的行里，被挪的最上（往上）/ 最下（往下）那一个，与它那个方向上紧挨着的、不是被挪的那一行。 */
function keyContext(rows: readonly Row[], sids: readonly string[], dir: -1 | 1): { anchor: TabRow; near: Row | undefined } | null {
  const vis = rows.filter((r) => r.tucked !== true);
  const set = new Set(sids);
  const idx = vis.flatMap((r, i) => (r.kind === "tab" && set.has(r.sid) ? [i] : []));
  if (idx.length === 0) return null;
  const at = dir === -1 ? idx[0] : idx[idx.length - 1];
  let j = at + dir;
  while (j >= 0 && j < vis.length && vis[j].kind === "tab" && set.has((vis[j] as TabRow).sid)) j += dir;
  return { anchor: vis[at] as TabRow, near: vis[j] };
}

/**
 * 标签页（选了几个 ⇒ 一起）上 / 下一格：组里换位；组里第一条再往上 ＝ 出组放到组前面，最后一条再往下 ＝ 出组放到组后面；
 * 往下碰到展开的组头 ＝ 进组排第一，往上碰到别的组的最后一条 ＝ 进那一组排它后面；收着的组整段跳过去。`null` ＝ 不动。
 */
function keyMoveRaw(rows: readonly Row[], sids: readonly string[], dir: -1 | 1): BarTo | null {
  const k = keyContext(rows, sids, dir);
  if (k === null) return null;
  const { anchor, near } = k;
  const own = anchor.gid === null ? -1 : headAt(rows, anchor.gid);
  if (dir === -1) {
    if (near === undefined) return null;
    if (near.kind === "head") return beforeGroup(rows, rows.indexOf(near));
    return { is: near.gid === anchor.gid ? "before" : "after", item: item(near) };
  }
  if (own >= 0 && (near === undefined || near.indent < anchor.indent)) return afterGroup(rows, own);
  if (near === undefined) return null;
  if (near.kind === "tab") return { is: "after", item: item(near) };
  const i = rows.indexOf(near);
  return near.collapsed ? afterGroup(rows, i) : firstIn(rows, i);
}

/**
 * `Alt+←` · 右键「移出分组」：出组，放到组后面（被挪的那几个里头一个在组里的那个组）；组后紧挨着别的组说不出 ⇒ 组前面；也说不出 ⇒ 那一层末尾。都散着 ⇒ `null`。
 */
function keyLeaveRaw(rows: readonly Row[], sids: readonly string[]): BarTo | null {
  const set = new Set(sids);
  const first = rows.find((r): r is TabRow => r.kind === "tab" && set.has(r.sid) && r.gid !== null);
  if (!first) return null;
  const h = headAt(rows, first.gid!);
  if (h < 0) return null;
  const g = rows[h] as HeadRow;
  return afterGroup(rows, h) ?? beforeGroup(rows, h) ?? (g.parent === null ? { is: "top" } : { is: "into", group: g.parent });
}

/** `Alt+→`：和上一行起一个新组（同一层）/ 进上一行那一组（它在别的组里 ⇒ 排它后面；它是收着的组头 ⇒ 排最后）；上一行是自己的组头 ⇒ `null`。 */
function keyJoinPrevRaw(rows: readonly Row[], sids: readonly string[]): BarTo | null {
  const k = keyContext(rows, sids, -1);
  if (k === null || k.near === undefined) return null;
  const { anchor, near } = k;
  if (near.kind === "head") return near.gid === anchor.gid || !near.collapsed ? null : { is: "into", group: near.gid };
  return near.gid === anchor.gid ? { is: "onto", item: item(near) } : { is: "after", item: item(near) };
}

/** 键盘那三样交出去的都过一遍 [`accept`]：落点正是被挪的那几条之一（选了几条、组后紧挨的那条也选着）⇒ 不交。 */
const asTabs = (rows: readonly Row[], sids: readonly string[], to: BarTo | null): BarTo | null => accept(rows, { kind: "tabs", sids }, to);
export const keyMoveTarget = (rows: readonly Row[], sids: readonly string[], dir: -1 | 1): BarTo | null => asTabs(rows, sids, keyMoveRaw(rows, sids, dir));
export const keyLeaveTarget = (rows: readonly Row[], sids: readonly string[]): BarTo | null => asTabs(rows, sids, keyLeaveRaw(rows, sids));
export const keyJoinPrevTarget = (rows: readonly Row[], sids: readonly string[]): BarTo | null => asTabs(rows, sids, keyJoinPrevRaw(rows, sids));

/** 组头上 `Alt+↑↓`：整组同一层里挪一格（越过前后那一项：一条标签，或一整组 ⇒ 落到那一组另一边，说不出 ⇒ `null`）。到头 ⇒ `null`。 */
export function keyGroupMoveTarget(rows: readonly Row[], gid: string, dir: -1 | 1): BarTo | null {
  const i = headAt(rows, gid);
  if (i < 0) return null;
  const h = rows[i];
  if (dir === -1) {
    for (let j = i - 1; j >= 0; j -= 1) {
      const r = rows[j];
      if (r.indent < h.indent) return null;
      if (r.indent !== h.indent) continue;
      return r.kind === "tab" ? { is: "before", item: item(r) } : beforeGroup(rows, j);
    }
    return null;
  }
  const j = subtreeEnd(rows, i);
  const r = rows[j];
  if (r === undefined || r.indent < h.indent) return null;
  return r.kind === "tab" ? { is: "after", item: item(r) } : afterGroup(rows, j);
}

/** 拖的时候栏自己滚：指针进列表上 / 下沿 24px 内 ⇒ 每帧滚多少（负 ＝ 往上），离边越近越快、贴边 12px。 */
export const AUTO_SCROLL_EDGE_PX = 24;
export const AUTO_SCROLL_MAX_PX = 12;
export function autoScrollStep(y: number, top: number, bottom: number): number {
  const speed = (d: number): number => Math.round((AUTO_SCROLL_MAX_PX * (AUTO_SCROLL_EDGE_PX - Math.max(0, d))) / AUTO_SCROLL_EDGE_PX);
  if (y < top + AUTO_SCROLL_EDGE_PX) return -speed(y - top);
  if (y > bottom - AUTO_SCROLL_EDGE_PX) return speed(bottom - y);
  return 0;
}
