/**
 * translate 的 mount（主窗口接线）：会话头一颗「译」（会话头的插件槽）· 卡上译文那一格（卡上的格口）· 盯视口 · 订 `translate` 主题。
 * - 每条会话（那台 · sid）一份此刻的样子：「译」开没开 · 目标语言 · 各段的格（读记录时行上带来的 · 回包 · 主题的体，收到就换，不攒、不比前后）。
 * - 盯视口：一块正文露出来（上下各多半屏）就记进那条会话「看着的段」，去抖 300 ms 交 `translate-want`；回包与主题的体照格换那几块。
 * - 切到原文是这扇窗自己的「在看什么」：只记在这里，不存、不告诉后端。
 */
import { budgetWithin, callTyped } from "../../ipc/chan-caller";
import type { Machine } from "../../ipc/origin";
import { copyText } from "../../copy-table";
import { button } from "../../kit/button";
import type { AppHost } from "../../ui-feature";
import { onHeadTool, onProse, type ProseSlot, type Tab } from "../sessions/public";
import type { TranslateNow } from "../../generated/translate/TranslateNow";
import type { TranslateUnit } from "../../generated/translate/TranslateUnit";
import type { CellState } from "../../generated/translate/CellState";
import { cellKey, compose, segCount, segKey, tailOf, translateCells } from "./translate-cell";

/** 视口里的段攒这么久没有新的就交。 */
export const WANT_QUIET_MS = 300;
/** 一问的期限。 */
const ASK_MS = 15_000;

/** 一条会话此刻的样子。 */
interface Session {
  origin: Machine;
  sid: string;
  /** 不知道（还没问过）⇒ `null`。 */
  on: boolean | null;
  lang: string | null;
  states: Map<string, CellState>;
  slots: Set<ProseSlot>;
  seen: Set<ProseSlot>;
  timer: ReturnType<typeof setTimeout> | null;
}

/** 收发那一层（缺省接真的；判据换替身）。 */
export interface TranslateIo {
  want(origin: Machine, sid: string, units: TranslateUnit[]): Promise<TranslateNow | null>;
  set(origin: Machine, sid: string, on: boolean): Promise<TranslateNow | null>;
}

export const REAL_IO: TranslateIo = {
  want: (origin, sid, units) => callTyped(origin, "translate-want", { sid, units }, budgetWithin(ASK_MS)),
  set: (origin, sid, on) => callTyped(origin, "translate-set", { sid, on }, budgetWithin(ASK_MS)),
};

/** 一扇窗里的那一份（判据直接建、喂替身）。 */
export class TranslateDesk {
  private readonly sessions = new Map<string, Session>();
  /** 这扇窗里切到原文的那几块（`segKey` 的块那一截 ＋ 会话）。 */
  private readonly original = new Set<string>();
  private readonly io: TranslateIo;
  private readonly headChanged: () => void;
  private readonly observe: (el: HTMLElement, seen: () => void) => void;

  constructor(io: TranslateIo, headChanged: () => void, observe?: (el: HTMLElement, seen: () => void) => void) {
    this.io = io;
    this.headChanged = headChanged;
    this.observe = observe ?? watchVisible;
  }

  private session(origin: Machine, sid: string): Session {
    const k = `${origin}\u0000${sid}`;
    let s = this.sessions.get(k);
    if (!s) {
      s = { origin, sid, on: null, lang: null, states: new Map(), slots: new Set(), seen: new Set(), timer: null };
      this.sessions.set(k, s);
    }
    return s;
  }

  /** 卡上的格口：一块正文建好了。 */
  prose(slot: ProseSlot): void {
    const s = this.session(slot.origin, slot.sid);
    for (const c of translateCells(slot.cells)) {
      const k = cellKey(c);
      if (k) s.states.set(k, c.state);
    }
    // 行上带着格 ⇒ 那台「译」是开着的（关着的读记录不出格）。
    if (s.on === null && translateCells(slot.cells).length > 0) s.on = true;
    s.slots.add(slot);
    this.paint(s, slot);
    this.observe(slot.el, () => {
      s.seen.add(slot);
      this.schedule(s);
    });
  }

  /** 收到一份此刻的样子（回包 · 主题的体）：照格换。 */
  apply(origin: Machine, sid: string, now: TranslateNow): void {
    const s = this.session(origin, sid);
    const wasOn = s.on;
    const relang = s.lang !== null && s.lang !== now.lang;
    if (relang) s.states.clear();
    s.on = now.on;
    s.lang = now.lang;
    for (const c of now.cells) {
      const k = cellKey(c);
      if (k) s.states.set(k, c.state);
    }
    for (const slot of [...s.slots]) {
      if (!slot.el.isConnected) {
        s.slots.delete(slot);
        s.seen.delete(slot);
        continue;
      }
      this.paint(s, slot);
    }
    if (wasOn !== s.on) this.headChanged();
    // 刚开 · 换了语言 ⇒ 看着的那几段再交一遍。
    if (now.on && (wasOn === false || relang)) this.schedule(s);
  }

  /** 主题来了没带体（超了上限 · 丢了）⇒ 带手上看着的段重问。 */
  changed(origin: Machine, sid: string, body: TranslateNow | undefined): void {
    if (body) this.apply(origin, sid, body);
    else this.schedule(this.session(origin, sid));
  }

  /** 那台的推送期间可能漏了（又接上 · 丢了几格）⇒ 那台每条会话都带手上看着的段重问。 */
  resync(origin: Machine): void {
    for (const s of this.sessions.values()) if (s.origin === origin) this.schedule(s);
  }

  /** 会话头那一颗（这条会话不知道开没开 ⇒ 先问一下，照「没开」画；已经排着问 ⇒ 不重新计时：会话头随别的会话一直在重画）。 */
  head(tab: Tab): HTMLElement {
    const s = this.session(tab.origin, tab.sessionId);
    if (s.on === null && s.timer === null) this.schedule(s);
    const on = s.on === true;
    const b = button({
      label: copyText("translate.head.toggle"),
      kind: "ghost",
      size: "compact",
      onClick: () => {
        this.io.set(s.origin, s.sid, !on).then(
          (now) => {
            if (now === null) return;
            this.apply(s.origin, s.sid, now);
            if (now.on) this.schedule(s);
          },
          (e: unknown) => console.warn("[translate] 开 · 关没问成：", e),
        );
      },
    });
    b.dataset.head = "translate";
    b.setAttribute("aria-pressed", on ? "true" : "false");
    b.title = copyText("translate.head.toggleTip");
    return b;
  }

  private schedule(s: Session): void {
    if (s.timer !== null) clearTimeout(s.timer);
    // 调度：合批 —— 屏上段连着变时攒 WANT_QUIET_MS 再问一次 translate-want（新的一变清掉上一个）
    s.timer = setTimeout(() => {
      s.timer = null;
      void this.ask(s);
    }, WANT_QUIET_MS);
  }

  private async ask(s: Session): Promise<void> {
    const units: TranslateUnit[] = [];
    for (const slot of s.seen) {
      if (!slot.el.isConnected) continue;
      for (let i = 0; i < segCount(slot.doc); i++) units.push({ id: slot.recordId, at: { t: "prose", b: slot.block, s: i } });
    }
    if (s.on === false && units.length === 0) return;
    // 问没成（那台没开 translate · 连接断了）⇒ 卡上照原文，不重试；下一回露出来的段再问。
    const now = await this.io.want(s.origin, s.sid, units).catch((e: unknown) => {
      console.warn("[translate] 要译文没问成：", e);
      return null;
    });
    if (now !== null) this.apply(s.origin, s.sid, now);
  }

  private paint(s: Session, slot: ProseSlot): void {
    const blockKey = `${s.origin}\u0000${s.sid}\u0000${slot.recordId}\u0000${slot.block}`;
    if (s.on !== true) {
      slot.show(slot.doc);
      return;
    }
    const original = this.original.has(blockKey);
    const c = compose(slot.doc, (i) => s.states.get(segKey(slot.recordId, slot.block, i)), original);
    const toggle = (): void => {
      if (this.original.has(blockKey)) this.original.delete(blockKey);
      else this.original.add(blockKey);
      this.paint(s, slot);
    };
    slot.show(c.doc, tailOf(c, original, toggle));
  }
}

/** 一块露出来了（上下各多半屏算露出来）就叫一声；只叫一次。 */
function watchVisible(el: HTMLElement, seen: () => void): void {
  if (typeof IntersectionObserver === "undefined") {
    seen();
    return;
  }
  const io = new IntersectionObserver(
    (entries) => {
      if (entries.some((e) => e.isIntersecting)) {
        io.disconnect();
        seen();
      }
    },
    { rootMargin: "50% 0px" },
  );
  io.observe(el);
}

export function wireTranslate(host: AppHost): void {
  const desk = new TranslateDesk(REAL_IO, () => host.sessionHead.render());
  onProse((slot) => desk.prose(slot));
  onHeadTool((tab) => desk.head(tab));
  host.onChanged("translate", (origin, change) => {
    if (change.all) desk.resync(origin);
    for (const cell of change.cells) {
      if (cell.key !== null) desk.changed(origin, cell.key, cell.body as TranslateNow | undefined);
    }
  });
}
