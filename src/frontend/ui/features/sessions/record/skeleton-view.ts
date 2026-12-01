/**
 * 〔骨架〕**骨架层**：拿到索引就画出总高与滚动条，**只物化可见区**。
 *
 * # 形状
 *
 * 已渲染的卡照旧由 `RecordTimeline` 按 seq 排；**没物化的那些 seq 区间**各由一块占位
 * （`.stream-skeleton-gap`，内联高度 = `SkeletonLedger.heightOf(lo, hi)`）顶住。
 * 占位本身也是 timeline 里的一个条目（`seq = lo - 0.5`，`kind: "card"`），于是：
 * - 岛里的卡按 seq 二分插入时**自然落在占位之后、下一个已渲染条目之前**；
 * - 相邻合并（重试细条 · 后台通知）看的左邻居（`peekPrev`）遇到占位就停 —— 岛的第一张卡**不会**
 *   跨过一段没渲染的历史并进上面那一张；
 * - `BranchFolder` 把没有 `data-id` 的元素当断 run（它的头注第 12 行）—— 占位不会被折进回退段。
 *
 * # 🔴 「骨架快」的主语是「只物化可见区」
 *
 * 占位只是一个有高度的空 div，**快的是它后面那件事**：滚动时只把**与视口相交的那一段**
 * （± `OVERSCAN` 屏）交给宿主建卡，其余的一张卡都不建。先全量渲染再盖一层骨架是假骨架 ——
 * 判据 `tests/frontend/ui/skeleton-view.vitest.ts` 的「只物化可见区」那一组钉的就是这件事。
 *
 * 反方向同样只认视口：离视口超过 ±`KEEP_SCREENS` 屏的已建卡交回占位（`release`，宿主滚动时调；tab 收起时只留视口那一截），
 * 建过的卡数因此有上界（判据同一个文件的「视口外的卡交回占位」那一组）。
 *
 * # 滚动补偿（手动，同 `fillAbove` 的纪律）
 *
 * 物化会把一段估高换成真高。规则：**视口里若有已渲染的卡，就钉住最上面那张的屏幕位置**；
 * 视口整个落在占位里就不补偿（占位上半段高度不变 ⇒ 视口停在它估算的那一行）。
 * 补偿期间关原生 `overflow-anchor`（WebView2 原生锚定与手动补偿叠加会 double-shift；
 * WebKitGTK 本来就没有），`finally` 里还原。
 *
 * # 买不到
 *
 * - **精度**：占位高是第一级粗估，滚到那里、建了卡才换成真高；
 * 视口上下几屏之内的占位行由 Worker 精算（第二级，`applyRefined` · `nearbyUnrefined`，宿主 `tab-stream-view.ts`），
 *   更远的一直是第一级。
 * - **正文从哪来归宿主**：主窗口 tab 先从 `TailWindow.pending` 拿（重放推过来的）、再从卡正文缓存拿（`body-cache.ts`：建过的 · 预取的），
 *   没有的按偏移取；查看器不留正文，交来的每一段都按偏移取（两边同一处切段：`rowRuns`）。
 * - **取多远与建多少分开**：建卡只建视口 ±`OVERSCAN`；视口 ±`PREFETCH_SCREENS` 屏里还是占位的交宿主 `prefetch`（只取正文、不建卡），
 *   一屏一屏往上翻时翻到的那一屏正文已在手上。
 * - **去取的那几段留着占位**（取回中，`materialize` 的返回值）：高不撤、不再交给宿主、不算 `isPending`；
 *   正文落地 `landed` 同一个任务里换成卡，取不到 `failed` 放回普通占位。交出去就撤高的话 ⇒ 内容整体上收、
 *   视口落到后面几行的占位里又去取，一路连锁、视口一直空着（台架 `perf-huge` 的 `stuck-jump` 量这一形）。
 * - 落地换卡在 `pinned` 里做（期间关原生锚定）：钉视口里的真卡，没有就钉视口里那块占位（取回中的那块被换掉 ⇒ 卡就画在它原位）；
 *   不交给原生锚定 —— 它会钉住视口里的大占位、把 scrollTop 一路往下补偿，视口出不了占位。
 * - 本模块**不排任何定时器**（`polling_registry` 对 rAF/setTimeout 逐文件计数）：
 *   触发全靠宿主转来的 scroll / resize 事件，一次调用内有界地多跑几轮收敛。
 */
import type { RecordTimeline } from "./record-timeline";
import { SkeletonLedger, type TurnFolds } from "./live-window";
import { initialColumnWidth } from "./height-estimate";
import type { HistoryIndex } from "../../../generated/sessions/HistoryIndex";
import { copyText } from "../../../copy-table";

/** 视口上下各多物化多少屏（相对视口高）。 */
const OVERSCAN = 0.5;
/** 一轮最多物化多少行 —— 估高荒谬地偏小时（一屏装下几千行），宁可分几轮也别一次建几千张卡。 */
const MAX_ROWS_PER_PASS = 300;
/** 一次 `fillVisible` 最多跑几轮（每轮之后真高替换估高，视口里可能又露出占位）。 */
const MAX_PASSES = 4;
/** 一块占位里一次至多预取几行（估高荒谬地偏小时，带里装得下几千行也只从靠视口那一端取这么多）。 */
const MAX_PREFETCH_ROWS = 600;

export const SKELETON_GAP_CLASS = "stream-skeleton-gap";

export interface SkeletonHost {
  /**
   * 把 seq ∈ `[lo, hi)` 的记录建成卡（宿主自己决定正文从哪来；拿不到的行跳过）。
   * 返回**正文本地没有、去取了**的那几段（半开区间，落在 `[lo, hi)` 里）：它们留着占位、标成取回中，
   * 落地时宿主调 [`SkeletonView.landed`]（取不到 ⇒ [`SkeletonView.failed`]）。
   */
  materialize(lo: number, hi: number): ReadonlyArray<readonly [number, number]>;
  /** 这几段（半开）已建的卡（`cards`）摘了、交回占位（[`SkeletonView.release`]）：宿主清掉还指着它们的表、重折。 */
  released(ranges: ReadonlyArray<readonly [number, number]>, cards: readonly HTMLElement[]): void;
  /**
   * 〔取多远与建多少分开〕视口 ±[`SkeletonView.PREFETCH_SCREENS`] 屏里还是占位的这一段（半开）：只把正文取到手上、不建卡
   * （宿主自己认哪几行已在手上、哪几行在途）。没有这一口的宿主（查看器）物化时照旧按偏移取。
   */
  prefetch?(lo: number, hi: number): void;
}

interface Gap {
  lo: number;
  hi: number;
  el: HTMLElement;
  /** 取回中：正文在路上，占位的高留着、不再交给宿主（10-10「视口里的占位一直不填」）。 */
  fetching: boolean;
}

export class SkeletonView {
  private gaps: Gap[] = [];
  private disposed = false;
  /** 列宽变了、在新列宽下作废、还没重交第二级的精算行。 */
  private stale = new Set<number>();
  /**
   * 账本只接了尾段那一截时，它之上那一截 `[0, head)`：不在账本里、不画占位，算「还在占位里」（迟到的行收纳、不建卡），
   * 也不交给宿主物化；整份到了（[`rebase`]）才画成普通占位。
   */
  private head = 0;

  constructor(
    private led: SkeletonLedger,
    private scrollEl: HTMLElement,
    private timeline: RecordTimeline,
    private host: SkeletonHost,
  ) {}

  get ledger(): SkeletonLedger {
    return this.led;
  }

  /**
   * 骨架接上：`[base, renderedFrom)` 画成一块占位（`renderedFrom` = 已渲染后缀的最低 seq；账本从 `base` 起，之上那一截见 `head`）。
   * 返回占位的像素高（0 ⇒ 没什么要顶的，本视图保持空）。
   */
  attach(renderedFrom: number): number {
    this.head = Math.min(renderedFrom, this.ledger.base);
    if (renderedFrom <= this.ledger.base) return 0;
    this.addGap(this.ledger.base, renderedFrom);
    return this.pendingHeight;
  }

  /**
   * 骨架接上：任意一组**不相交**的 seq 区间画成占位（查看器用 —— 它首屏除了尾巴，
   * 可能还有一个深链岛，已渲染集不是后缀）。空区间与越出账本的部分照收（高按账本算，越界为 0）。
   *
   * 视口稳定：**钉住视口里最上面那张已渲染卡的屏幕位置**（占位可能同时插在它上方和下方，
   * 按 ΔscrollHeight 补偿只对「全插在上方」成立）；视口里没有已渲染卡就不补偿。
   * 同一个同步任务里测 → 插 → 回写，期间关原生锚定、`finally` 还原（同 `fillAbove` 的纪律）。
   * 返回占位的像素高合计。
   */
  attachGaps(gaps: ReadonlyArray<readonly [number, number]>): number {
    const el = this.scrollEl;
    const anchor = this.firstVisibleIn(el.querySelector<HTMLElement>(".stream-content"));
    const anchorTop = anchor ? anchor.getBoundingClientRect().top : 0;
    try {
      el.style.overflowAnchor = "none";
      for (const [lo, hi] of gaps) if (hi > lo) this.addGap(lo, hi);
      if (anchor && anchor.isConnected) {
        const delta = anchor.getBoundingClientRect().top - anchorTop;
        if (delta !== 0) el.scrollTop += delta;
      }
    } finally {
      el.style.overflowAnchor = "";
    }
    return this.pendingHeight;
  }

  /** 这个 seq 还在占位里（没物化）吗 —— 宿主据此决定迟到的行直接建卡还是收纳。取回中的不算（已经交出去了，到了就建）。 */
  isPending(seq: number): boolean {
    return seq < this.head || this.gaps.some((g) => !g.fetching && seq >= g.lo && seq < g.hi);
  }

  /**
   * 取回的正文落地：`[lo, hi)` 那块取回中的占位撤掉、`draw` 把卡建进去，**同一个任务里**换 ——
   * 中间没有「占位撤了、卡还没到」的一帧（那一帧内容整体上收，视口落到后面几行的占位里，又去取那几行：连锁）。
   * 视口钉法同 [`pinned`]；视口正落在这块上 ⇒ 卡就画在它原来的位置。
   */
  landed(lo: number, hi: number, draw: () => void): void {
    if (this.disposed) {
      draw();
      return;
    }
    this.pinned(() => {
      for (const g of this.gaps.filter((x) => x.fetching && x.lo < hi && x.hi > lo)) this.dropGap(g);
      draw();
    });
  }

  /**
   * 整份账本到了（同一个 seq 空间、盖得住这一份的每一行）：换上它，各块占位按它改高，账本之上那一截（`head`）画成普通占位。
   * 视口钉法同 [`pinned`]。
   */
  rebase(ledger: SkeletonLedger): void {
    if (this.disposed) {
      this.led = ledger;
      return;
    }
    this.pinned(() => {
      this.led = ledger;
      this.refreshHeights();
      if (this.head > 0) this.cover(0, this.head);
      this.head = 0;
    });
  }

  /** 取不到：`[lo, hi)` 那块取回中的占位变回普通占位（下次滚到 / 跳到再交给宿主）。 */
  failed(lo: number, hi: number): void {
    if (this.disposed) return;
    for (const g of this.gaps.filter((x) => x.fetching && x.lo < hi && x.hi > lo)) this.dropGap(g);
    this.restore(lo, hi);
  }

  /**
   * 〔大折叠〕折着的过程那几段（seq 半开区间）与过程行（`turn-fold.ts` 给）：账本把折着的按 0 高、开头那一行加一条过程行的高；
   * 滚动物化时扣掉折着的那几段（留成 0 高的占位，展开了再照常物化）。变了 ⇒ 占位改高，视口钉法同 `applyRefined`。
   */
  setFolds(f: TurnFolds): void {
    if (this.disposed || !this.ledger.setFolds(f)) return;
    this.reheightPinned();
  }

  /** 占位里还有多少行 */
  get pendingRows(): number {
    return this.gaps.reduce((s, g) => s + (g.fetching ? 0 : g.hi - g.lo), 0);
  }

  /** 占位的像素高合计 */
  get pendingHeight(): number {
    return this.gaps.reduce((s, g) => s + this.ledger.heightOf(g.lo, g.hi), 0);
  }

  get gapCount(): number {
    return this.gaps.length;
  }

  /** 索引续传接上新行之后，重算每块占位的高（行没变，高可能从 0 变成估值）。 */
  refreshHeights(): void {
    for (const g of this.gaps) g.el.style.height = `${this.ledger.heightOf(g.lo, g.hi)}px`;
  }

  /**
   * 〔第二级〕Worker 精算回来的高换进账本、占位跟着改高。视口钉法同物化：
   * 视口里有已渲染的卡 ⇒ 钉住它的屏幕位置；视口整个落在占位里 ⇒ 钉住那块占位的顶（它上面的改动不许把视口推走）。
   */
  applyRefined(entries: Iterable<readonly [number, number]>): void {
    if (this.disposed || !this.ledger.refine(entries)) return;
    this.reheightPinned();
  }

  /**
   * 〔「列宽变化只重算已精算过的」〕列宽变了（宿主现量的 `.stream-content` 宽）：账本整份按新列宽重估、
   * 占位改高（视口钉法同 `applyRefined`），在新列宽下作废的那几行精算记进待重交（[`takeStale`]，不论离视口多远）。
   * 差不到 1px ⇒ 没变，什么都不动、回 `false`。
   */
  relayout(colW: number, force = false): boolean {
    if (this.disposed) return false;
    const cur = this.ledger.columnWidth ?? initialColumnWidth();
    if (!force && Math.abs(colW - cur) < 1) return false;
    const near = this.ledger.count > SkeletonView.LAZY_ROWS ? this.nearRange(SkeletonView.NEAR_SCREENS) : undefined;
    for (const s of this.ledger.relayout(colW, near)) this.stale.add(s);
    this.reheightPinned();
    return true;
  }

  /** 账本行数过了这个数，改列宽才只当场估视口附近（小账本整份估也就几毫秒）。 */
  static readonly LAZY_ROWS = 20_000;
  /** 视口上下各几屏算「附近」。 */
  static readonly NEAR_SCREENS = 3;
  /** 视口拿不到布局（后台 tab）时「附近」取账本尾上这么多行（tab 多半停在底部）。 */
  static readonly TAIL_ROWS = 300;

  /**
   * 改列宽之后远处还没按新列宽估的行，补一段（至多 `max` 行）：变了 ⇒ 占位改高、钉视口（同 `applyRefined`）。
   * 回：还剩没有（宿主空闲时接着补，`tab-stream-view.ts::settleLayoutLater`）。
   */
  settleLayout(max: number): boolean {
    if (this.disposed) return false;
    if (this.ledger.settle(max)) this.reheightPinned();
    return this.ledger.staleRows > 0;
  }

  /**
   * 视口上下各 `screens` 屏那一段的 seq 区间（半开）。视口拿不到布局 ⇒ 账本尾上 [`TAIL_ROWS`] 行；
   * 视口里一块占位都不碰（整屏是已建的卡）⇒ 占位尾上那几行（紧挨着已建的卡）。
   */
  private nearRange(screens: number): readonly [number, number] {
    const end = this.ledger.endSeq;
    const tail = [Math.max(this.ledger.base, end - SkeletonView.TAIL_ROWS), end] as const;
    const view = this.scrollEl.getBoundingClientRect();
    if (view.height <= 0) return tail;
    const top = view.top - view.height * screens;
    const bottom = view.bottom + view.height * screens;
    let lo = Infinity;
    let hi = -Infinity;
    for (const g of this.gaps) {
      const r = g.el.getBoundingClientRect();
      if (r.bottom <= top || r.top >= bottom || r.height <= 0) continue;
      lo = Math.min(lo, this.ledger.seqAt(g.lo, g.hi, Math.max(0, top - r.top)));
      hi = Math.max(hi, Math.min(g.hi, this.ledger.seqAt(g.lo, g.hi, Math.min(r.height, bottom - r.top)) + 1));
    }
    if (lo === Infinity) {
      const last = this.gaps.reduce((m, g) => Math.max(m, g.hi), this.ledger.base);
      return [Math.max(this.ledger.base, last - SkeletonView.TAIL_ROWS), last];
    }
    return [lo, hi];
  }

  /** 取走至多 `max` 行待重交的精算行（按 seq 升序）。 */
  takeStale(max: number): number[] {
    const out = [...this.stale].sort((a, b) => a - b).slice(0, max);
    for (const s of out) this.stale.delete(s);
    return out;
  }

  /** 交出去却没换进账本的（算的途中列宽又变了 ⇒ 那一批作废）放回待重交。 */
  returnStale(seqs: Iterable<number>): void {
    for (const s of seqs) if (!this.ledger.isRefined(s)) this.stale.add(s);
  }

  /** 还有几行待重交。 */
  get staleCount(): number {
    return this.stale.size;
  }

  /** 账本的高变了：占位改高，钉住视口 —— 视口里有已渲染的卡 ⇒ 钉它；整个落在占位里 ⇒ 钉那块占位的顶。 */
  private reheightPinned(): void {
    this.pinned(() => this.refreshHeights());
  }

  /**
   * 〔第二级「按需 ＋ 后台」〕视口上下各 `screens` 屏之内、还在占位里、没精算过的行（按 seq 升序）。
   * 视口拿不到布局 ⇒ 空（不猜）。远处的一行都不给 —— 「全量精算」那一版不建（规模那一段）。
   */
  nearbyUnrefined(screens: number): number[] {
    const view = this.scrollEl.getBoundingClientRect();
    if (view.height <= 0) return [];
    const top = view.top - view.height * screens;
    const bottom = view.bottom + view.height * screens;
    const out: number[] = [];
    for (const g of this.gaps) {
      const r = g.el.getBoundingClientRect();
      if (r.bottom <= top || r.top >= bottom || r.height <= 0) continue;
      const i = this.ledger.seqAt(g.lo, g.hi, Math.max(0, top - r.top));
      const j = Math.min(g.hi, this.ledger.seqAt(g.lo, g.hi, Math.min(r.height, bottom - r.top)) + 1);
      for (let s = i; s < j; s++) if (!this.ledger.isRefined(s)) out.push(s);
    }
    return out;
  }

  /** 与视口相交的第一块占位（视口里没有已渲染卡时拿它当钉子）。 */
  private visibleGap(): HTMLElement | null {
    const view = this.scrollEl.getBoundingClientRect();
    if (view.height <= 0) return null;
    for (const g of this.gaps) {
      const r = g.el.getBoundingClientRect();
      if (r.bottom > view.top && r.top < view.bottom) return g.el;
    }
    return null;
  }

  /**
   * **只物化可见区**：找出与视口（± `OVERSCAN` 屏）相交的占位，只把相交那一段交给宿主建卡。
   * 返回本次物化的行数（含不建卡的零高行）。
   *
   * 视口拿不到布局（高 0：tab 不可见 / 测试环境没给几何）⇒ 什么都不做 —— **不猜**。
   */
  fillVisible(): number {
    if (this.disposed) return 0;
    let total = 0;
    for (let pass = 0; pass < MAX_PASSES && this.gaps.length > 0; pass++) {
      const n = this.fillOnce();
      if (n === 0) break;
      total += n;
    }
    this.prefetchBand();
    return total;
  }

  /**
   * 视口 ±`PREFETCH_SCREENS` 屏里还是占位的那几段交宿主预取（折着的过程扣掉；每块占位至多 [`MAX_PREFETCH_ROWS`] 行，
   * 从靠视口那一端取）。视口拿不到布局 ⇒ 不交。
   */
  private prefetchBand(): void {
    if (!this.host.prefetch) return;
    const view = this.scrollEl.getBoundingClientRect();
    if (view.height <= 0) return;
    const top = view.top - view.height * SkeletonView.PREFETCH_SCREENS;
    const bottom = view.bottom + view.height * SkeletonView.PREFETCH_SCREENS;
    const mid = (view.top + view.bottom) / 2;
    const ranges: Array<[Gap, number, number]> = [];
    for (const g of this.gaps) {
      if (g.fetching) continue;
      const r = g.el.getBoundingClientRect();
      if (r.height <= 0 || r.bottom <= top || r.top >= bottom) continue;
      const i = this.ledger.seqAt(g.lo, g.hi, Math.max(0, top - r.top));
      const j = Math.min(g.hi, this.ledger.seqAt(g.lo, g.hi, Math.min(r.height, bottom - r.top)) + 1);
      if (j <= i) continue;
      if (j - i <= MAX_PREFETCH_ROWS) ranges.push([g, i, j]);
      else if ((r.top + r.bottom) / 2 < mid) ranges.push([g, j - MAX_PREFETCH_ROWS, j]);
      else ranges.push([g, i, i + MAX_PREFETCH_ROWS]);
    }
    for (const [, i, j] of this.withoutFolded(ranges)) this.host.prefetch(i, j);
  }

  /** 视口上下各留几屏已建的卡，更远的交回占位（每多留一屏约多一万个 DOM 元素、帧间隔不随它变；两屏够来回看几眼不用重取）。 */
  static readonly KEEP_SCREENS = 2;
  /** 视口上下各几屏只取正文、不建卡（交宿主 `prefetch`）：比留卡的带宽，翻到那里时正文已在手上。 */
  static readonly PREFETCH_SCREENS = 2.5;

  /**
   * **物化的反方向**：离视口超过 ±`screens` 屏的已建卡交回占位（滚回来照物化可见区那条路重建）。
   * 只在轮与回答的开头切（[`cutsAt`]）：调用与它的结果、并进左邻居的那几行总在同一段里。
   * 摘之前把这一段的真高量进账本（`measured`）⇒ 占位与摘下来的卡一样高，总高不变；视口钉法同 [`pinned`]。
   * 取回中的占位隔开的两边各算各的。视口拿不到布局 ⇒ 什么都不做。返回交回的行数。
   */
  release(screens: number = SkeletonView.KEEP_SCREENS): number {
    if (this.disposed) return 0;
    const view = this.scrollEl.getBoundingClientRect();
    if (view.height <= 0) return 0;
    const top = view.top - view.height * screens;
    const bottom = view.bottom + view.height * screens;
    const ranges: Array<readonly [number, number]> = [];
    for (const cuts of this.cutsAt()) {
      let k = 0;
      while (k + 1 < cuts.length && cuts[k + 1].top <= top) k++;
      if (k > 0) ranges.push([cuts[0].seq, cuts[k].seq]);
      const j = cuts.findIndex((c) => c.top >= bottom);
      if (j >= 0 && j < cuts.length - 1) ranges.push([cuts[j].seq, cuts[cuts.length - 1].seq]);
    }
    // 折着的过程里建过的卡（轮次落地之前建的那一截尾巴 · 展开过又收起的）：0 高、看不见，一并交回 0 高的占位（不量：折着量出来是 0，不是它的真高）
    const folded = this.foldedBuilt(ranges);
    if (ranges.length === 0 && folded.length === 0) return 0;
    let n = 0;
    const cards: HTMLElement[] = [];
    this.pinned(() => {
      const heights = ranges.map(([a, b]) => this.measure(a, b));
      for (const h of heights) this.ledger.measured(h);
      for (const [a, b] of [...ranges, ...folded]) {
        const gaps = new Set(this.gaps.map((g) => g.el));
        const gone = new Set<HTMLElement>();
        for (const e of this.timeline.removeBetween(a, b)) {
          if (!gaps.has(e.element)) cards.push(e.element);
          gone.add(e.element);
          e.element.remove();
        }
        this.gaps = this.gaps.filter((g) => !gone.has(g.el));
        this.cover(a, b);
        n += b - a;
      }
    });
    this.host.released([...ranges, ...folded], cards);
    return n;
  }

  /**
   * 账本里折着的那几段（`foldedRanges`，后端给的段）里还建着卡的、不在 `taken` 里的、里面没有取回中的占位的那几段。
   * 折着的段两头是边界（轮的开头 · 露着的那一条），调用与它的结果、并进左邻居的那几行都在段里。
   */
  private foldedBuilt(taken: ReadonlyArray<readonly [number, number]>): Array<readonly [number, number]> {
    const spans = this.ledger.foldedRanges;
    if (spans.length === 0) return [];
    const out: Array<readonly [number, number]> = [];
    for (const [a, b] of spans) {
      if (taken.some(([x, y]) => x <= a && b <= y)) continue;
      if (this.gaps.some((g) => g.fetching && g.lo < b && g.hi > a)) continue;
      const gapEls = new Set(this.gaps.map((g) => g.el));
      if (this.timeline.between(a, b).some((e) => !gapEls.has(e.element))) out.push([a, b]);
    }
    return out;
  }

  /**
   * 能切的地方（已建的、轮的开头 · 带正文的回答，按 seq 升序、带屏幕上的顶），被取回中的占位隔成几串。
   * 人说的话之前、回答正文之前不会有还没回结果的调用，也不会有要并进它的左邻居（重试细条 · 后台通知各并各的）。
   */
  private cutsAt(): Array<Array<{ seq: number; top: number }>> {
    const out: Array<Array<{ seq: number; top: number }>> = [[]];
    for (const e of this.timeline.between(this.ledger.base - 1, this.ledger.endSeq)) {
      if (e.element.classList.contains(SKELETON_GAP_CLASS)) {
        if (e.element.dataset.skeletonFetching !== undefined) out.push([]);
        continue;
      }
      const f = this.ledger.factsOf(e.seq);
      if (e.kind !== "card" || !f || f.dr !== "card" || !(f.t === "reply" || f.hu)) continue;
      const r = e.element.getBoundingClientRect();
      if (r.width === 0 && r.height === 0) continue; // 藏着的（折着的过程里建过的卡）
      out[out.length - 1].push({ seq: e.seq, top: r.top });
    }
    return out;
  }

  /**
   * `[a, b)` 这一段每行在流里占多高（`a`、`b` 都是已建的切点）：一个条目占到下一个条目的顶（夹在中间的过程行 · 收起行算它的）；
   * 没建卡的行 0；段里的占位那几行照账本、不量，多出来的（排在占位后面的那几样）算前一张卡的。
   */
  private measure(a: number, b: number): Array<[number, number]> {
    const byEl = new Map(this.gaps.map((g) => [g.el, g]));
    const px = new Map<number, number>();
    const inGap = new Set<number>();
    let prev: { top: number; seq: number; gap: Gap | undefined } | null = null;
    let card: number | null = null;
    const close = (top: number): void => {
      if (!prev) return;
      const h = top - prev.top;
      if (!prev.gap) px.set(prev.seq, (px.get(prev.seq) ?? 0) + h);
      else if (card !== null) px.set(card, (px.get(card) ?? 0) + Math.max(0, h - this.ledger.heightOf(prev.gap.lo, prev.gap.hi)));
    };
    for (const e of this.timeline.between(a, b)) {
      const r = e.element.getBoundingClientRect();
      if (r.width === 0 && r.height === 0) continue;
      const gap = byEl.get(e.element);
      if (gap) for (let q = gap.lo; q < gap.hi; q++) inGap.add(q);
      close(r.top);
      prev = { top: r.top, seq: e.seq, gap };
      if (!gap) card = e.seq;
    }
    const end = this.timeline.between(b, b + 1)[0]?.element;
    if (end) close(end.getBoundingClientRect().top);
    const out: Array<[number, number]> = [];
    for (let q = a; q < b; q++) if (!inGap.has(q)) out.push([q, px.get(q) ?? 0]);
    return out;
  }

  /** 跳转用：确保 seq 附近 `±radius` 行已物化（不管在不在视口里）。 */
  ensure(seq: number, radius = 30): void {
    this.ensureRange(seq - radius, seq + radius + 1);
  }

  /** 确保 seq ∈ `[lo, hi)` 已物化（不管在不在视口里；查看器首屏的尾巴与深链岛走这里）。 */
  ensureRange(from: number, to: number): void {
    const lo = Math.max(this.ledger.base, from);
    const hi = Math.min(this.ledger.endSeq, to);
    const ranges: Array<[Gap, number, number]> = [];
    for (const g of this.gaps) {
      if (g.fetching) continue;
      const a = Math.max(g.lo, lo);
      const b = Math.min(g.hi, hi);
      if (b > a) ranges.push([g, a, b]);
    }
    this.materializeRanges(ranges, false);
  }

  /**
   * 物化过、正文却没取到的 `[lo, hi)` 放回占位（宿主按偏移取那一段失败了）：下次滚到 / 跳到再交给宿主。
   * 只放回还没被占位盖着的那几段；视口钉法同 `applyRefined`。
   */
  restore(lo: number, hi: number): void {
    if (this.disposed) return;
    const a = Math.max(this.ledger.base, lo);
    const b = Math.min(this.ledger.endSeq, hi);
    const free: Array<[number, number]> = [];
    let at = a;
    for (const g of this.gaps) {
      if (g.hi <= at || g.lo >= b) continue;
      if (g.lo > at) free.push([at, g.lo]);
      at = Math.max(at, g.hi);
    }
    if (at < b) free.push([at, b]);
    if (free.length === 0) return;
    this.pinned(() => {
      for (const [x, y] of free) this.cover(x, y);
    });
  }

  /** `[x, y)` 画成一块占位，与紧挨着的占位并成一块（不留几块拼起来的占位）。 */
  private cover(x: number, y: number): void {
    let lo = x;
    let hi = y;
    for (const g of [...this.gaps]) {
      if (g.fetching || (g.hi !== lo && g.lo !== hi)) continue;
      lo = Math.min(lo, g.lo);
      hi = Math.max(hi, g.hi);
      this.dropGap(g);
    }
    this.addGap(lo, hi);
  }

  private dropGap(g: Gap): void {
    this.timeline.removeByElement(g.el);
    g.el.remove();
    const i = this.gaps.indexOf(g);
    if (i >= 0) this.gaps.splice(i, 1);
  }

  /**
   * 在视口上方 / 里面插卡（宿主按偏移取回的正文落地）：**钉住视口里最上面那张已渲染卡的屏幕位置**，
   * 视口里没有已渲染的卡 ⇒ 钉住与视口相交的那块占位。期间关原生锚定、`finally` 还原（同 `fillAbove` 的纪律）。
   */
  pinned(fn: () => void): void {
    const el = this.scrollEl;
    const anchor = this.visibleRenderedAnchor() ?? this.visibleGap();
    const anchorTop = anchor ? anchor.getBoundingClientRect().top : 0;
    try {
      el.style.overflowAnchor = "none";
      fn();
      if (anchor && anchor.isConnected) {
        const delta = anchor.getBoundingClientRect().top - anchorTop;
        if (delta !== 0) el.scrollTop += delta;
      }
    } finally {
      el.style.overflowAnchor = "";
    }
  }

  dispose(): void {
    this.disposed = true;
    for (const g of this.gaps) {
      this.timeline.removeByElement(g.el);
      g.el.remove();
    }
    this.gaps = [];
  }

  // ── 内部 ──────────────────────────────────────────────────────────────

  private fillOnce(): number {
    const view = this.scrollEl.getBoundingClientRect();
    if (view.height <= 0) return 0;
    const over = view.height * OVERSCAN;
    const top = view.top - over;
    const bottom = view.bottom + over;
    const ranges: Array<[Gap, number, number]> = [];
    for (const g of this.gaps) {
      if (g.fetching) continue;
      const r = g.el.getBoundingClientRect();
      if (r.height <= 0) {
        // 只剩不占高的行（注入进调用那一行的工具结果 · 不建卡的行）：落在视口带里就整块物化，不然它永远留着（工具那一步缺结果）。
        // 折着的过程那几段下面 `withoutFolded` 照样扣掉（藏起来的占位量出来也是 0 高，走的是这一支）。
        if (r.top >= top && r.top <= bottom) ranges.push([g, g.lo, g.hi]);
        continue;
      }
      if (r.bottom <= top || r.top >= bottom) continue;
      const y0 = Math.max(0, top - r.top);
      const y1 = Math.min(r.height, bottom - r.top);
      const i = this.ledger.seqAt(g.lo, g.hi, y0);
      let j = Math.min(g.hi, this.ledger.seqAt(g.lo, g.hi, y1) + 1);
      if (j - i > MAX_ROWS_PER_PASS) {
        // 估高荒谬地偏小：从**靠近已渲染内容的那一端**取（占位下沿贴着已渲染的尾巴时从下往上）
        const nearBottom = y1 >= r.height - 1;
        if (nearBottom) {
          ranges.push([g, j - MAX_ROWS_PER_PASS, j]);
          continue;
        }
        j = i + MAX_ROWS_PER_PASS;
      }
      if (j > i) ranges.push([g, i, j]);
    }
    return this.materializeRanges(this.withoutFolded(ranges), true);
  }

  /** 每一段扣掉折着的过程（`[g, i, j)` 拆成不碰折着那几段的几小段）。 */
  private withoutFolded(ranges: Array<[Gap, number, number]>): Array<[Gap, number, number]> {
    const folded = this.ledger.foldedRanges;
    if (folded.length === 0) return ranges;
    const out: Array<[Gap, number, number]> = [];
    for (const [g, i, j] of ranges) {
      let at = i;
      for (const [a, b] of folded) {
        if (b <= at || a >= j) continue;
        if (a > at) out.push([g, at, a]);
        at = Math.max(at, b);
        if (at >= j) break;
      }
      if (at < j) out.push([g, at, j]);
    }
    return out;
  }

  private materializeRanges(ranges: ReadonlyArray<readonly [Gap, number, number]>, compensate: boolean): number {
    if (ranges.length === 0) return 0;
    const el = this.scrollEl;
    const anchor = compensate ? this.visibleRenderedAnchor() : null;
    const anchorTop = anchor ? anchor.getBoundingClientRect().top : 0;
    let n = 0;
    try {
      el.style.overflowAnchor = "none";
      for (const [, i, j] of ranges) {
        // 同一块占位可能拆成几小段：前一段物化后它已经劈开了 ⇒ 现找覆盖 [i, j) 的那一块。
        const g = this.gaps.find((x) => !x.fetching && x.lo <= i && j <= x.hi);
        if (!g) continue;
        const away = this.host.materialize(i, j);
        this.splitGap(g, i, j);
        // 去取的那几段：占位的高留着（不撤），标成取回中，落地时 `landed` 原地换成卡
        for (const [a, b] of away) {
          const x = Math.max(a, i);
          const y = Math.min(b, j);
          if (y > x) this.addGap(x, y, true);
        }
        n += j - i;
      }
      if (anchor && anchor.isConnected) {
        const delta = anchor.getBoundingClientRect().top - anchorTop;
        if (delta !== 0) el.scrollTop += delta;
      }
    } finally {
      el.style.overflowAnchor = "";
    }
    return n;
  }

  /** 视口里最上面那张**已渲染**的元素（不是占位）；没有 ⇒ null。 */
  private visibleRenderedAnchor(): HTMLElement | null {
    return this.firstVisibleIn(this.gaps[0]?.el.parentElement ?? this.scrollEl.querySelector<HTMLElement>(".stream-content"));
  }

  private firstVisibleIn(content: HTMLElement | null): HTMLElement | null {
    if (!content) return null;
    const view = this.scrollEl.getBoundingClientRect();
    if (view.height <= 0) return null;
    for (const child of Array.from(content.children)) {
      const c = child as HTMLElement;
      if (c.classList.contains(SKELETON_GAP_CLASS)) continue;
      const r = c.getBoundingClientRect();
      if (r.bottom > view.top && r.top < view.bottom) return c;
    }
    return null;
  }

  /** `[i, j)` 已物化：占位 `[lo, hi)` 收成 `[lo, i)` ＋ `[j, hi)`（空的那半拆掉）。 */
  private splitGap(g: Gap, i: number, j: number): void {
    const { lo, hi } = g;
    const idx = this.gaps.indexOf(g);
    if (idx < 0) return;
    if (i > lo) {
      g.hi = i;
      g.el.dataset.skeletonHi = String(i);
      g.el.style.height = `${this.ledger.heightOf(lo, i)}px`;
    } else {
      this.timeline.removeByElement(g.el);
      g.el.remove();
      this.gaps.splice(idx, 1);
    }
    if (j < hi) this.addGap(j, hi);
  }

  private addGap(lo: number, hi: number, fetching = false): void {
    const el = document.createElement("div");
    el.className = SKELETON_GAP_CLASS;
    if (fetching) el.dataset.skeletonFetching = "";
    el.setAttribute("aria-hidden", "true");
    el.dataset.skeletonLo = String(lo);
    el.dataset.skeletonHi = String(hi);
    el.style.height = `${this.ledger.heightOf(lo, hi)}px`;
    this.timeline.insert({ seq: lo - 0.5, element: el, kind: "card" });
    const gap: Gap = { lo, hi, el, fetching };
    const at = this.gaps.findIndex((x) => x.lo > lo);
    if (at < 0) this.gaps.push(gap);
    else this.gaps.splice(at, 0, gap);
  }
}

/** 骨架里要按偏移取回的一段：seq `[a, b)` ＝ 字节 `[offset, until)`（`record-reads.ts::readRange` 的入参）。 */
export interface RowRun {
  a: number;
  b: number;
  offset: number;
  until: number;
}

/**
 * **`[lo, hi)` 里要按偏移取回的那几段**（主窗口 tab 与查看器同一处）：会建卡（含注入细条）、`have` 里没有的行连成段，
 * 夹在中间不建卡的行（不进界面 · 标题 · 不画的来源）不切段（多几十字节，省一次往返），已经有的行切段；段的两头都是要的行。
 * 回来的载荷里也就可能带着夹在中间那几行 —— 宿主只认要的那几行时按那一行的 `dr` 筛。
 */
export function rowRuns(ledger: SkeletonLedger, lo: number, hi: number, have: (seq: number) => boolean): RowRun[] {
  const out: RowRun[] = [];
  let open: [number, number] | null = null;
  const close = (): void => {
    if (!open) return;
    const first = ledger.factsOf(open[0])!;
    const last = ledger.factsOf(open[1] - 1)!;
    out.push({ a: open[0], b: open[1], offset: first.o, until: last.o + last.n });
    open = null;
  };
  for (let s = lo; s < hi; s++) {
    const f = ledger.factsOf(s);
    if (f === undefined) continue;
    if (have(s)) {
      close();
      continue;
    }
    if (f.dr === undefined) continue;
    if (open) open[1] = s + 1;
    else open = [s, s + 1];
  }
  close();
  return out;
}

/** 从后端拿骨架索引的结局。 */
export type LedgerFetch =
  | { ok: true; ledger: SkeletonLedger; end: number }
  | { ok: false; reason: string };

/**
 * 把一次骨架索引的回包（`session-reads.ts::readSessionIndex`）折成账本。`base` = 这份索引第一行的 seq
 * （冷启动 0；续传 = 旧账本的 `endSeq`，由调用方 `append`）。
 */
export function ledgerFromIndex(
  res: { available: boolean; reason?: string; end: number; pages: readonly HistoryIndex[] },
  base = 0,
): LedgerFetch {
  if (!res.available) return { ok: false, reason: res.reason ?? copyText("skeletonView.ledgerFromIndex.noIndex") };
  return { ok: true, ledger: new SkeletonLedger(base, res.pages), end: res.end };
}
