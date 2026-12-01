/**
 * tab 栏上的拖拽状态机：栏内拖动（排序 · 中间停住起新组 · 拖进拖出组 · 整组拖进别的组）· 拖出右缘松手撕成独立窗口 ·
 * 往上 / 下 / 左拖出栏或按 Esc 取消。
 *
 * 「落在哪」全在 `tab-drop.ts`（纯函数，算成交给后端的那一句意图 `BarTo`；判据直接打它）；这里只管量尺寸、挂 / 摘 document 监听、
 * 影子 · 插入线 · 目标框 · 小标签、停留计时器，以及松手那一刻经组的账交 `{what, to}`（`TabBarPrefs.barMove`）。
 * 交完不改顺序、不改 `Tab.group`：后端算好写到各台，那台推 `changed {groups}`，组的账重读一次，栏照新的那一份 `bar` 摆。
 * 插入线 · 目标框照算出来的 `BarTo` 画（画什么就交什么）；算不出（`null`）⇒ 不画、松手不交。
 * 与 tab 栏视图的约定：**拖拽进行中不重排 tab 栏**（`deferRefresh`），被挡下的刷新收尾时补一次。
 */
import {
  autoScrollStep,
  dwellCandidate,
  keyGroupMoveTarget,
  keyJoinPrevTarget,
  keyLeaveTarget,
  keyMoveTarget,
  pickDrop,
  DRAG_THRESHOLD_PX,
  DWELL_MS,
  DWELL_MOVE_PX,
  type Dragged,
  type Row,
  type RowRect,
} from "./tab-drop";
import type { TabStore } from "./tab-store";
import type { TabBarPrefs } from "./tab-bar-prefs";
import type { BarTo } from "../../generated/sessions/BarTo";
import type { BarWhat } from "../../generated/sessions/BarWhat";
import { copyText } from "../../copy-table";
import { dispatcher, type OverlayHandle } from "../../keybindings/registry";
import { statusDot } from "../../kit/status-dot";
import { dotOf, stateWord } from "./session-face";
import s from "./tab-group.module.css";

/** 拖拽要宿主做的几件事。 */
export interface TabBarDragHost {
  refreshTabBar(): void;
  /** 拖出右缘松手 ⇒ 在落点屏幕坐标开独立窗口（与右键「在新窗口打开」同一个动作）。 */
  openInNewWindow(sid: string, screenX?: number, screenY?: number): Promise<void>;
  /** 新起的组画出来了：组头名字框立刻打开。 */
  renameGroupNow(gid: string): void;
  /** 按下的这一个在多选里（≥2）⇒ 选中的全部（按栏里的顺序）；否则只有它。 */
  selectedFor(sid: string): string[];
}

/** 拖拽要读的栏（`TabBarView` 的那几格）。 */
export interface TabBarDragView {
  readonly tabButtons: ReadonlyMap<string, { root: HTMLElement }>;
  readonly listEl: HTMLElement;
  measureRows(): RowRect[];
  /** 栏里从上到下的行（键盘挪位按看到的顺序算）。 */
  rows(): Row[];
  groupParts(gid: string): { wrap: HTMLElement; head: HTMLElement; list: HTMLElement } | undefined;
}

/** 拖出栏右缘多远算「松开在新窗口打开」。 */
const DETACH_PX = 16;
/** 影子离窗口底边至少留这么多（影子高 28 ＋ 余量）。 */
const GHOST_ROOM_PX = 34;
/** 插入线左端离列表左边（空心圆的圆心在这里）。 */
const LINE_INSET_PX = 6;

/** 拖整组之后要吞掉的那次组头 click 的键（与 sid 分开：组 id 与 sid 不同源）。 */
const groupClickKey = (gid: string): string => `\u0000group:${gid}`;

type DragState = {
  /** 按下的那一个（多选拖时是其中之一）；拖整组时是组 id。 */
  sid: string;
  /** 拖的是什么（起拖那一刻定：多选 ⇒ 选中的全部；整组 ⇒ 它能嵌进的那几组）。 */
  what: Dragged;
  /** 变暗的那几块（源行 / 整个组）。 */
  dim: HTMLElement[];
  /** 最近一次指针位置（自动滚的那几帧里没有 mousemove，照它重算落点）。 */
  lastX: number;
  lastY: number;
  /** 自动滚的那一帧（`null` ＝ 没在滚）。 */
  scrollRaf: number | null;
  /** 松手时交的那一句（`null` ＝ 这里落不下）。 */
  drop: BarTo | null;
  /** 停留正攒在谁身上（[`rowKey`]；`null` ＝ 指针不在任何一行的中间一半）。 */
  dwellKey: string | null;
  /** 停留已经攒满的那一行。计时器到点才写，抖动 / 换目标即清回 `null`。 */
  dwellArmed: string | null;
  dwellX: number;
  dwellY: number;
  /** 停留计时器句柄。`teardownDrag` 必须清 —— 否则它会在拖拽结束后才到点。 */
  dwellTimer: number | null;
  startX: number;
  startY: number;
  bar: DOMRect;
  root: HTMLElement;
  dragging: boolean;
  armed: boolean;
  cancel: boolean;
  ghost: HTMLElement | null;
  ghostText: HTMLElement | null;
  line: HTMLElement | null;
  overlay: OverlayHandle | null;
  /**
   * 栏里每一行的矩形，起拖后第一次要用时量一次，之后 mousemove 只做算术（每次都量 ＝ 每次一次强制同步布局）。
   * 栏滚动 / 窗口尺寸变 ⇒ `onInvalidate` 置回 `null`，下一次 mousemove 重量；拖拽期间整刷挂起（`deferRefresh`）。
   */
  rects: RowRect[] | null;
  onInvalidate: () => void;
  onMove: (e: MouseEvent) => void;
  onUp: (e: MouseEvent) => void;
};

export class TabBarDrag {
  /**
   * 拖拽状态。同一时刻只允许一个拖拽；`null` ＝ 当前无拖拽。
   * - mousedown（左键，非子动作按钮）记录起点 → 候选拖拽（dragging=false）
   * - document mousemove 越过 4px 阈值 → dragging=true，建影子、源行变暗
   * - 指针拖离竖栏右缘（clientX > 右缘 + 16）→ armed（松手即开独立窗口）
   * - 指针往上 / 下 / 左出栏 → cancel（松手什么都不变）；Esc 任何时候 ＝ 取消
   * - document mouseup：armed → openInNewWindow(落点)；cancel → 不变；否则交落点。都抑制紧随的 click
   */
  private drag: DragState | null = null;
  /** 此刻画着的目标框 / 小标签 / 点亮的那一块（换落点只动旧的与新的）。 */
  private marked: { box: HTMLElement | null; pill: HTMLElement | null; hot: HTMLElement | null } = { box: null, pill: null, hot: null };
  /** 此刻画着的是哪个落点（同一个落点的 mousemove 不再碰 DOM；矩形作废时清回 `null` 重画）。 */
  private markedKey: string | null = "";
  /** 拖拽进行中有人要求刷 tab 栏 —— 记一笔，`teardownDrag` 收尾时补一次。 */
  private tabBarDirtyDuringDrag = false;
  /** 拖拽结束后要抑制掉紧随 mouseup 的那次 click 的 sid（拖完不切 Tab）；click handler 命中后清零。 */
  private suppressClickSid: string | null = null;

  constructor(
    private readonly store: TabStore,
    private readonly prefs: TabBarPrefs,
    private readonly barEl: HTMLElement,
    private readonly view: TabBarDragView,
    private readonly host: TabBarDragHost,
  ) {}

  /**
   * tab 栏视图每次要整刷之前先问这一句 —— **拖拽进行中（真起拖了）就别刷**，记一笔脏，收尾时补一次。
   * 守的是 `dragging`：按下还没动那一段照常刷新（与点击没有区别）。
   */
  deferRefresh(): boolean {
    if (this.drag?.dragging) {
      this.tabBarDirtyDuringDrag = true;
      return true;
    }
    return false;
  }

  /** 拖整组刚结束的那次 click 不收展、不改名。一次性消费。 */
  takeSuppressedHeadClick(gid: string): boolean {
    return this.takeSuppressedClick(groupClickKey(gid));
  }

  /** 拖拽刚结束的那次 click 不切 Tab（drag-then-release ≠ 选中）。一次性消费：命中返回 `true` 并清掉。 */
  takeSuppressedClick(sid: string): boolean {
    if (this.suppressClickSid === sid) {
      this.suppressClickSid = null;
      return true;
    }
    return false;
  }

  /** 拖拽起点（左键 mousedown）。只是候选：记录起点 ＋ 挂 document 级 mousemove/mouseup，越过阈值才真拖。 */
  begin(e: MouseEvent, sid: string, root: HTMLElement): void {
    this.start(e, sid, { kind: "tabs", sids: [] }, root);
  }

  /** 按住组头：候选拖整个组（越过阈值才真拖；没越 ⇒ 组头照常点）。 */
  beginGroup(e: MouseEvent, gid: string, head: HTMLElement): void {
    this.start(e, gid, this.groupDragged(gid), head);
  }

  /** 拖整组：它此刻能嵌进的那几组 · 能不能嵌进去 · 能不能挪到顶层，照组的账（后端判好的 `into` · `can.nest` · `can.top`）。 */
  private groupDragged(gid: string): Dragged {
    const col = this.prefs.collections.find((c) => c.id === gid);
    const top = col?.can?.top;
    return { kind: "group", gid, parent: col?.parent ?? null, into: col?.into ?? [], nest: col?.can?.nest === undefined || col.can.nest.can === "yes", ...(top?.can === "yes" ? { top: true as const } : {}) };
  }

  private start(e: MouseEvent, sid: string, what: Dragged, root: HTMLElement): void {
    if (this.drag) return;
    this.suppressClickSid = null;
    const onMove = (ev: MouseEvent): void => this.onDragMove(ev);
    const onUp = (ev: MouseEvent): void => this.onDragUp(ev);
    const onInvalidate = (): void => {
      if (this.drag) this.drag.rects = null;
      this.markedKey = null;
    };
    this.drag = {
      sid,
      what,
      dim: [],
      lastX: e.clientX,
      lastY: e.clientY,
      scrollRaf: null,
      startX: e.clientX,
      startY: e.clientY,
      bar: this.barEl.getBoundingClientRect(),
      root,
      dragging: false,
      armed: false,
      cancel: false,
      drop: null,
      dwellKey: null,
      dwellArmed: null,
      dwellX: e.clientX,
      dwellY: e.clientY,
      dwellTimer: null,
      ghost: null,
      ghostText: null,
      line: null,
      overlay: null,
      rects: null,
      onInvalidate,
      onMove,
      onUp,
    };
    document.addEventListener("mousemove", onMove);
    document.addEventListener("mouseup", onUp);
    // `scroll` 不冒泡，捕获阶段挂在 `barEl` 上才收得到栏里任何一层滚动。
    this.barEl.addEventListener("scroll", onInvalidate, true);
    window.addEventListener("resize", onInvalidate);
  }

  /** document mousemove：阈值判定 → 起拖；随后跟随 · 判 armed / 出栏取消 · 停留 · 落点 · 画。 */
  private onDragMove(e: MouseEvent): void {
    const d = this.drag;
    if (!d) return;

    // 主键已松开（mouseup 在窗口外丢失）→ 收尾取消，不交（落点不可信）。
    if ((e.buttons & 1) === 0) {
      const wasDragging = d.dragging;
      const key = this.clickKey(d);
      this.teardownDrag();
      if (wasDragging) this.suppressClickSid = key;
      return;
    }

    if (!d.dragging) {
      if (Math.hypot(e.clientX - d.startX, e.clientY - d.startY) <= DRAG_THRESHOLD_PX) return;
      e.preventDefault();
      this.startDragging(d);
    }

    if (d.ghost) {
      // 跟着指针、偏右下；贴着窗口底边时收到指针上方（拖出栏底取消时影子要看得见）。
      d.ghost.style.left = `${e.clientX + 8}px`;
      d.ghost.style.top = `${Math.min(e.clientY + 8, window.innerHeight - GHOST_ROOM_PX)}px`;
    }
    d.lastX = e.clientX;
    d.lastY = e.clientY;
    this.track(d);
  }

  private clickKey(d: DragState): string {
    return d.what.kind === "group" ? groupClickKey(d.what.gid) : d.sid;
  }

  /** 隐藏组的 id（组的账里 `kind = hidden` 那一组；还没读到 ⇒ `null`）。 */
  private hiddenGid(): string | null {
    return this.prefs.hiddenGroup()?.id ?? null;
  }

  /** 照指针此刻的位置判 armed / 出栏 / 落点并画；指针进栏顶 / 栏底那一段 ⇒ 栏自己滚（滚的那几帧里也走这里）。 */
  private track(d: DragState): void {
    const e = { clientX: d.lastX, clientY: d.lastY };

    // 撕成独立窗口只认一个标签页（拖整组 / 几个一起拖出右缘 ＝ 出栏取消）。
    const armed = d.what.kind === "tabs" && d.what.sids.length <= 1 && e.clientX > d.bar.right + DETACH_PX;
    // 栏量不出尺寸（`width` 为 0：没布局的环境）⇒ 不判出栏。
    const outside = d.bar.width > 0 && (e.clientX < d.bar.left || e.clientX > d.bar.right + DETACH_PX || e.clientY < d.bar.top || e.clientY > d.bar.bottom);
    const cancel = !armed && outside;
    if (armed !== d.armed || cancel !== d.cancel) {
      d.armed = armed;
      d.cancel = cancel;
      this.paintGhost(d);
    }
    if (armed || cancel) {
      this.clearDwell(d);
      this.mark(null);
      this.autoScroll(d, 0);
      return;
    }
    const list = this.view.listEl.getBoundingClientRect();
    this.autoScroll(d, list.height > 0 ? autoScrollStep(e.clientY, list.top, list.bottom) : 0);
    this.updateDwell(e.clientX, e.clientY);
    d.drop = pickDrop(this.dragRects(), e.clientY, d.what, d.dwellArmed);
    this.mark(d.drop);
  }

  /** 栏自己滚：每帧滚 `step`（0 ＝ 停）。滚了矩形作废，下一帧照最近的指针位置重算落点。 */
  private autoScroll(d: DragState, step: number): void {
    if (step === 0) {
      if (d.scrollRaf !== null) cancelAnimationFrame(d.scrollRaf);
      d.scrollRaf = null;
      return;
    }
    if (d.scrollRaf !== null) return;
    const frame = (): void => {
      const cur = this.drag;
      if (cur !== d) return;
      d.scrollRaf = null;
      const list = this.view.listEl;
      const before = list.scrollTop;
      const r = list.getBoundingClientRect();
      list.scrollTop += autoScrollStep(d.lastY, r.top, r.bottom);
      if (list.scrollTop === before) return; // 到头了：停（指针再动会再起）
      d.rects = null;
      this.markedKey = null;
      this.track(d);
    };
    // 调度：自链 —— 拖到栏顶 / 栏底那一段时每帧滚一下再排下一帧；指针离开那一段、滚到头或收尾时停
    d.scrollRaf = requestAnimationFrame(frame);
  }

  /** 越过阈值那一刻：源行变暗、建影子（状态点 ＋ 标题，同行上的写法）与插入线、接管 Esc。 */
  private startDragging(d: DragState): void {
    d.dragging = true;
    if (d.what.kind === "group") {
      const wrap = this.view.groupParts(d.what.gid)?.wrap;
      d.dim = wrap ? [wrap] : [d.root];
    } else {
      d.what = { kind: "tabs", sids: this.host.selectedFor(d.sid) };
      const sids = d.what.sids;
      d.dim = sids.map((x) => this.view.tabButtons.get(x)?.root).filter((x): x is HTMLElement => x !== undefined);
    }
    for (const el of d.dim) el.classList.add("dragging");
    const ghost = document.createElement("div");
    ghost.className = "tab-drag-ghost one-line";
    // 几个一起拖：影子叠一层。
    if (d.what.kind === "tabs" && d.what.sids.length > 1) ghost.classList.add(s.ghostStack);
    const tab = d.what.kind === "tabs" ? this.store.tabs.get(d.sid) : undefined;
    if (tab) ghost.appendChild(statusDot(dotOf(tab), stateWord(tab), "compact"));
    const text = document.createElement("span");
    ghost.appendChild(text);
    document.body.appendChild(ghost);
    d.ghost = ghost;
    d.ghostText = text;
    const line = document.createElement("div");
    line.className = s.dropLine;
    line.hidden = true;
    document.body.appendChild(line);
    d.line = line;
    // Esc 走弹层栈（不手搓 window 级 Esc 监听）：拖拽中按 Esc ＝ 取消。
    d.overlay = {
      handleEsc: () => {
        this.cancelDrag();
      },
    };
    dispatcher.pushOverlay(d.overlay);
    this.paintGhost(d);
  }

  /** 影子的字与样子：照常（标题）· armed（松开在新窗口打开）· 出栏（松开取消，变灰）。 */
  private paintGhost(d: DragState): void {
    if (!d.ghost || !d.ghostText) return;
    d.ghost.classList.toggle("armed", d.armed);
    d.ghost.classList.toggle(s.ghostCancel, d.cancel);
    d.ghostText.textContent = d.armed && d.what.kind === "tabs"
      ? copyText("tabBarDrag.onDragMove.detachHint")
      : d.cancel
        ? copyText("tabDrop.ghost.cancel")
        : this.ghostLabel(d);
  }

  /** 影子照常写什么：标题（几个一起 ⇒ 后面「+N」）/ 整组 ⇒「名字 · 栏里这一组底下几条」。 */
  private ghostLabel(d: DragState): string {
    if (d.what.kind === "group") {
      const gid = d.what.gid;
      const col = this.prefs.collections.find((c) => c.id === gid);
      return copyText("tabDrop.ghost.group", { name: col?.name ?? "", n: this.groupSids(gid).length });
    }
    const tab = this.store.tabs.get(d.sid);
    const title = tab ? tab.title : "";
    const n = d.what.sids.length;
    return n > 1 ? copyText("tabDrop.ghost.many", { title, n: n - 1 }) : title;
  }

  /** 组 `gid` 整棵子树里栏上的那几条（照栏里的先后）。 */
  private groupSids(gid: string): string[] {
    const rows = this.view.rows();
    const i = rows.findIndex((r) => r.kind === "head" && r.gid === gid);
    if (i < 0) return [];
    const out: string[] = [];
    for (let j = i + 1; j < rows.length && rows[j].indent > rows[i].indent; j += 1) {
      const r = rows[j];
      if (r.kind === "tab") out.push(r.sid);
    }
    return out;
  }

  /** 拖拽期间用的矩形：缓存里有就用缓存，没有（刚起拖 / 刚过期）才量一次。 */
  private dragRects(): RowRect[] {
    const d = this.drag;
    if (!d) return this.view.measureRows();
    if (d.rects === null) d.rects = this.view.measureRows();
    return d.rects;
  }

  private clearDwell(d: DragState): void {
    if (d.dwellTimer !== null) window.clearTimeout(d.dwellTimer);
    d.dwellTimer = null;
    d.dwellKey = null;
    d.dwellArmed = null;
  }

  /**
   * 停留判定：指针在某行的**中间一半**里停 ≥ 400ms 且抖动 < 4px ⇒ 攒满（拖标签：落在它身上起新组；拖整组：进那一组）。
   * 用计时器，不在 `mousemove` 里数时间：指针停住之后 `mousemove` 就不来了。
   * 三种情况清零重来：换了一行 · 不在任何一行的中段 · 离锚点超过 `DWELL_MOVE_PX`。
   */
  private updateDwell(clientX: number, clientY: number): void {
    const d = this.drag;
    if (!d) return;
    const hovered = dwellCandidate(this.dragRects(), clientY, d.what, this.hiddenGid());
    const moved = Math.hypot(clientX - d.dwellX, clientY - d.dwellY);
    if (hovered === d.dwellKey && moved < DWELL_MOVE_PX) return; // 还在攒，别打断计时
    this.clearDwell(d);
    d.dwellKey = hovered;
    d.dwellX = clientX;
    d.dwellY = clientY;
    if (hovered === null) return;
    // 调度：一次性 —— 指针停在一行的中间一半满 400ms 才算压住；换目标 / 抖动 / 收尾时清
    d.dwellTimer = window.setTimeout(() => {
      const cur = this.drag;
      if (!cur || cur.dwellTimer === null || cur.dwellKey !== hovered) return;
      cur.dwellTimer = null;
      cur.dwellArmed = hovered;
      // 攒满那一刻就给反馈（指针停着不动 ⇒ 不会再有 `mousemove` 来重算）。
      cur.drop = pickDrop(this.dragRects(), cur.lastY, cur.what, cur.dwellArmed);
      if (!cur.armed && !cur.cancel) this.mark(cur.drop);
    }, DWELL_MS);
  }

  /**
   * 照落点画（`null` ＝ 不画：落不下 · armed / 出栏取消 · 收尾）：
   * - 某条前 / 后：2px accent 线，落在组里画在那一块里面、块边点亮；落在顶层通栏、哪块都不亮。
   * - 落在某条身上：那一行 2px 外框 ＋ 底色 ＋ 右侧小标签（建分组）；它在组里 ⇒ 那一块也点亮（新组套在里面）。
   * - 进某组末尾：组头外框 ＋ 小标签（进「名字」），那一块点亮。
   * - 顶层末尾：线画在栏里最后一行（隐藏组之前）下沿。
   */
  private mark(to: BarTo | null): void {
    const key = to === null ? "" : JSON.stringify(to);
    if (key === this.markedKey) return;
    this.markedKey = key;
    let box: HTMLElement | null = null;
    let pillText: string | null = null;
    let hot: HTMLElement | null = null;
    let lineY: number | null = null;
    let lineGid: string | null = null;
    const rects = to === null ? [] : this.dragRects();
    if (to?.is === "onto") {
      box = this.view.tabButtons.get(to.item.sid)?.root ?? null;
      pillText = copyText("tabDrop.pill.found");
      // 落在组员身上：新组套在那一组里 ⇒ 那一块点亮。
      const sid = to.item.sid;
      const r = rects.find((x) => x.kind === "tab" && x.sid === sid);
      if (r?.kind === "tab" && r.gid !== null) hot = this.view.groupParts(r.gid)?.wrap ?? null;
    } else if (to?.is === "into") {
      const parts = this.view.groupParts(to.group);
      box = parts?.head ?? null;
      const col = this.prefs.collections.find((c) => c.id === to.group);
      pillText = col ? copyText("tabDrop.pill.join", { name: col.name }) : null;
      hot = parts?.wrap ?? null;
    } else if (to?.is === "before" || to?.is === "after") {
      const sid = to.item.sid;
      const r = rects.find((x) => x.kind === "tab" && x.sid === sid);
      if (r && r.kind === "tab") {
        lineY = to.is === "before" ? r.top : r.top + r.height;
        lineGid = r.gid;
        if (r.gid !== null) hot = this.view.groupParts(r.gid)?.wrap ?? null;
      }
    } else if (to?.is === "top") {
      const hid = this.hiddenGid();
      const hidAt = hid === null ? -1 : rects.findIndex((x) => x.kind === "head" && x.gid === hid);
      const body = hidAt < 0 ? rects : rects.slice(0, hidAt);
      const last = body.filter((r) => r.height > 0).sort((a, b) => a.top - b.top).at(-1);
      lineY = last ? last.top + last.height : this.view.listEl.getBoundingClientRect().top;
    }
    if (this.marked.box !== box) {
      this.marked.box?.classList.remove("drop-onto");
      box?.classList.add("drop-onto");
      this.marked.box = box;
    }
    this.marked.pill?.remove();
    this.marked.pill = null;
    if (box && pillText !== null) {
      const pill = document.createElement("span");
      pill.className = s.pill;
      pill.textContent = pillText;
      box.appendChild(pill);
      this.marked.pill = pill;
    }
    if (this.marked.hot !== hot) {
      this.marked.hot?.classList.remove(s.hot);
      hot?.classList.add(s.hot);
      this.marked.hot = hot;
    }
    const line = this.drag?.line;
    if (line) {
      line.hidden = lineY === null;
      if (lineY !== null) {
        // 组里 ⇒ 线的左右端都在块里面；顶层 ⇒ 栏的两边。
        const wrap = (lineGid !== null ? this.view.groupParts(lineGid)?.wrap : undefined) ?? this.view.listEl;
        const r = wrap.getBoundingClientRect();
        const left = r.left + LINE_INSET_PX;
        line.style.left = `${left}px`;
        line.style.width = `${Math.max(0, r.right - LINE_INSET_PX - left)}px`;
        line.style.top = `${lineY - 1}px`;
      }
    }
  }

  /**
   * 交一次落点：经组的账交 `{what, to}`，不改顺序、不改组（推来的那一份 `bar` 到了才换）。
   * 回包起了新组 ⇒ 那一组画出来时名字框打开；没送到的那几台照「分组没交成」说（组的账里说）。
   * 没拉过组表的实例（撕离出来的查看窗）⇒ 什么都不交。
   */
  drop(what: BarWhat, to: BarTo): void {
    if (!this.prefs.collectionsLoaded) return;
    void this.prefs.barMove(what, to).then((made) => {
      if (made !== null) this.prefs.whenDrawn(made, () => this.host.renameGroupNow(made));
    });
  }

  /** 几条标签页那一句的 `what`（这扇窗不认得的 sid 不交）。 */
  private tabsWhat(sids: readonly string[]): BarWhat {
    const items = sids.flatMap((sid) => {
      const t = this.store.tabs.get(sid);
      return t ? [{ machine: t.origin, sid }] : [];
    });
    return { is: "tabs", items };
  }

  /**
   * 键盘挪位（焦点在栏里 `Alt+↑↓`）：标签页（选了几个 ⇒ 一起）上 / 下一格；组头 ⇒ 整组一格。
   * 落点按看到的行算（`tab-drop.ts::keyMoveTarget` · `keyGroupMoveTarget`），交法同拖放。
   */
  keyMove(row: { kind: "tab"; sids: readonly string[] } | { kind: "head"; gid: string }, dir: -1 | 1): void {
    if (row.kind === "head") {
      const to = keyGroupMoveTarget(this.view.rows(), row.gid, dir);
      if (to !== null) this.drop({ is: "group", id: row.gid }, to);
      return;
    }
    const to = keyMoveTarget(this.view.rows(), row.sids, dir);
    if (to !== null) this.drop(this.tabsWhat(row.sids), to);
  }

  /** `Alt+←`：出组，放到组后面。 */
  keyLeave(sids: readonly string[]): void {
    const to = keyLeaveTarget(this.view.rows(), sids);
    if (to !== null) this.drop(this.tabsWhat(sids), to);
  }

  /** `Alt+→`：和上一行起一个新组 / 进上一行的组。 */
  keyJoinPrev(sids: readonly string[]): void {
    const to = keyJoinPrevTarget(this.view.rows(), sids);
    if (to !== null) this.drop(this.tabsWhat(sids), to);
  }

  /**
   * 右键 / 命令「新建分组」：几条 ⇒ 后面几条落在头一条身上（后端起组名，同拖放起新组）；
   * 只有一条 ⇒ 组的账先给它建组（名字后端照它起）再进组。新组画出来时名字框打开。
   */
  foundNow(sids: readonly string[]): void {
    if (!this.prefs.collectionsLoaded || sids.length === 0) return;
    const [first, ...rest] = sids;
    const t = this.store.tabs.get(first);
    if (!t) return;
    if (rest.length > 0) {
      this.drop(this.tabsWhat(rest), { is: "onto", item: { machine: t.origin, sid: first } });
      return;
    }
    void this.prefs.foundOne(first).then((gid) => {
      if (gid !== null) this.prefs.whenDrawn(gid, () => this.host.renameGroupNow(gid));
    });
  }

  /** 右键 / 命令「分组 ▸ 某组」：这几个挪进那个组、排最后（同拖进组）。 */
  joinNow(sids: readonly string[], gid: string): void {
    this.drop(this.tabsWhat(sids), { is: "into", group: gid });
  }

  /** 右键 / 命令「移出分组」：这几个出组、放到组后面。 */
  leaveNow(sids: readonly string[]): void {
    this.keyLeave(sids);
  }

  /** Esc：取消这次拖拽（什么都不变），抑制紧随的 click。 */
  private cancelDrag(): void {
    const d = this.drag;
    if (!d) return;
    const { dragging } = d;
    const key = this.clickKey(d);
    this.teardownDrag();
    if (dragging) this.suppressClickSid = key;
  }

  /** 收尾：拆 document listener、清影子 / 插入线 / 目标框 / 源行变暗 / 弹层、清空拖拽状态。 */
  private teardownDrag(): void {
    const d = this.drag;
    if (!d) return;
    document.removeEventListener("mousemove", d.onMove);
    document.removeEventListener("mouseup", d.onUp);
    this.barEl.removeEventListener("scroll", d.onInvalidate, true);
    window.removeEventListener("resize", d.onInvalidate);
    this.clearDwell(d);
    this.mark(null);
    d.ghost?.remove();
    d.line?.remove();
    if (d.overlay) dispatcher.popOverlay(d.overlay);
    if (d.scrollRaf !== null) cancelAnimationFrame(d.scrollRaf);
    d.root.classList.remove("dragging");
    for (const el of d.dim) el.classList.remove("dragging");
    this.drag = null;
    // 拖拽期间被守卫挡下的那些刷新，在这里补一次（必须在 `this.drag = null` 之后，否则被自己的守卫挡回去）。
    if (this.tabBarDirtyDuringDrag) {
      this.tabBarDirtyDuringDrag = false;
      this.host.refreshTabBar();
    }
  }

  /** document mouseup：收尾；armed ⇒ 在落点开独立窗口；出栏 ⇒ 取消；否则交落点（落不下 ⇒ 什么都不交）。 */
  private onDragUp(e: MouseEvent): void {
    const d = this.drag;
    if (!d) return;
    const { dragging, armed, cancel, sid, what, drop } = d;
    const key = this.clickKey(d);
    this.teardownDrag();
    if (!dragging) return; // 没越阈值 = 纯点击，交给 click handler 正常切 Tab / 收展组。
    this.suppressClickSid = key;
    if (cancel) return;
    if (armed) {
      // 撕窗口这一路不交落点。
      void this.host.openInNewWindow(sid, e.screenX, e.screenY);
      return;
    }
    if (drop === null) return;
    this.drop(what.kind === "group" ? { is: "group", id: what.gid } : this.tabsWhat(what.sids), drop);
  }
}
