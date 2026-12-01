/**
 * **一个子运行的时间线**：按运行读那台后端的记录，用与主运行同一套渲染器画；尾巴上留一块给活卡（宿主画）。
 * agent 窗口里的消息流就是它（`views/agent-window.ts`）。回退掉的那几条按那份记录的主线外清单折起来（第一页到了冷读一次 `history-branch`）。
 *
 * 两条读法：
 * - **按视口取**（宿主交了滚动容器 `scrollEl`）：头一页（`history-run`）读到那个子运行自己那份记录的路径后，问那份记录的骨架索引
 *   （`history-index`），整份画成占位（`SkeletonView`），只按视口取正文建卡（`rowRuns` → `readRange`），视口外的交回占位 ——
 *   与独立查看窗同一套骨架与取法。首屏取尾巴或开头那几条（宿主的 `startAt` 说）；宿主滚动时调 [`RunTimeline.onScroll`]。`refresh` 再来 ⇒ 从索引读到的字节往后再问，
 *   新长的那一截接成占位，人在离底一屏以内就取那一截。走这一条时 `more` 恒假（没有「一趟读不完」）。
 * - **按页续读**（没交 `scrollEl`，或索引要不到）：`refresh` 从上次读到的字节续读，一趟至多 [`RUN_PAGES_PER_REFRESH`] 页，
 *   每页的行当场建卡；读失败只在尾巴上挂一句，已画出来的不擦。
 */
import type { LineRecord } from "../../../generated/sessions/LineRecord";
import type { JsonlLinePayload } from "../../../generated/JsonlLinePayload";
import type { Machine } from "../../../ipc/origin";
import { loadRunPage, readBranch, readRange, type RunPage, type RunWhich } from "./record-reads";
import { readSessionIndex } from "../session-reads";
import { BranchFolder, type BranchList } from "./branch-fold";
import { markCardId } from "./render-stream-record";
import { buildStepsCard } from "./cards";
import { RecordTimeline } from "./record-timeline";
import { SkeletonView, ledgerFromIndex, rowRuns } from "./skeleton-view";
import type { MessageStream } from "./stream";
import { copyText } from "../../../copy-table";
import { sayFailure } from "../../../kit/detail";
import { observeForEnhance } from "./render";

/** 走骨架时首屏先取几行（尾巴或开头，宿主说；之后照视口取）。 */
const SKELETON_FIRST_ROWS = 30;

/** 走骨架时的那一套：账本与视图 · 按行号排卡的时间线 · 那份记录 · 索引读到哪个字节 · 画过的行。 */
interface Skeleton {
  view: SkeletonView;
  timeline: RecordTimeline;
  path: string;
  indexEnd: number;
  drawn: Set<number>;
}

/** 渲染器给出来的那一形（`cards/index.ts::renderMessage` 的结果，只取要用的两种）。 */
export type RunRender = (
  rec: LineRecord,
) => { kind: "card"; element: HTMLElement } | { kind: "steps"; units: HTMLElement[] } | { kind: "skip" };

/** 一次最多续读几页（一页 ≤ 1 MiB；再多下一次运行表变了再读）。 */
export const RUN_PAGES_PER_REFRESH = 8;

export interface RunTimelineDeps {
  origin: Machine;
  /** 父记录路径（派出它的那个会话的记录）。 */
  parent: string;
  which: RunWhich;
  render: RunRender;
  /** 读到一条带对账键的记录（撤这个子运行同一次应答的活卡）。 */
  onRecord?: (rid: string) => void;
  /** 读法（判据换成假的；缺 ＝ 经通道问那台后端）。 */
  load?: (from: number) => Promise<RunPage>;
  /**
   * 惰路渲染（`RenderContext.lazy`）留下的代码块 / 公式占位：交给这个滚动容器，滚进视口再补（与主窗口 / 查看窗同一套）。
   * 缺 ＝ 渲染器当场补完，这里什么都不做。
   */
  enhanceRoot?: HTMLElement;
  /** 那份记录的主线外清单怎么问（判据换成假的；缺 ＝ 经通道问 `history-branch`）。 */
  branch?: (path: string) => Promise<BranchList>;
  /** 宿主的滚动容器：交了 ⇒ 按视口取（见文件头），骨架照它的视口物化 · 交回；缺 ⇒ 按页续读。 */
  scrollEl?: HTMLElement;
  /** 按视口取时首屏取哪头（缺 ⇒ 尾巴）。 */
  startAt?: () => "head" | "tail";
  /** 按视口取时，一段卡落地之后（宿主要贴底就在这时贴）。 */
  landed?: () => void;
  /** 按视口取时，一段卡建完之后宿主要做的（段缝落在调用与结果中间时把先画成独立条的结果并进调用那张卡）：交回从时间线摘掉的卡。 */
  afterDraw?: () => readonly HTMLElement[];
  /** 按视口取时，交回占位的那几张卡（宿主清掉还指着它们的表）。 */
  forget?: (cards: readonly HTMLElement[]) => void;
}

export class RunTimeline {
  readonly element: HTMLElement;
  readonly body: HTMLElement;
  /** 活卡画在这里（由宿主画）。 */
  readonly live: HTMLElement;
  private end = 0;
  private loading: Promise<void> | null = null;
  private again = false;
  /** 上一次读失败挂在尾巴上的那一行（下次读成了就摘；已经画出来的记录不动）。 */
  private errorEl: HTMLElement | null = null;
  /** 那一句是哪一下没成的：问索引（下次问得到就摘）· 读正文（那一段取到才摘）。 */
  private errorFrom: "index" | "read" = "read";
  /** 读到过的那份记录（查看器整份打开用）。 */
  path: string | null = null;
  private readonly folder: BranchFolder;
  /** 主线外清单问过没有（一份记录问一次）。 */
  private branchAsked = false;
  /** 走骨架时的那一套（见文件头）；`null` ⇒ 按页续读。 */
  private skel: Skeleton | null = null;
  /** 问过骨架索引没有（头一页到了问一次；要不到就一直按页续读）。 */
  private skelAsked = false;

  constructor(private readonly deps: RunTimelineDeps) {
    this.element = document.createElement("div");
    this.element.className = "block-body block-agent-body";
    this.body = document.createElement("div");
    this.body.dataset.role = "run-body";
    this.live = document.createElement("div");
    this.element.append(this.body, this.live);
    this.body.textContent = copyText("kit.state.reading");
    this.folder = new BranchFolder(this.body);
  }

  /** 从上次读到的地方续读（正在读 ⇒ 读完再来一次）。 */
  refresh(): Promise<void> {
    if (this.loading) {
      this.again = true;
      return this.loading;
    }
    this.loading = this.pull().finally(() => {
      this.loading = null;
      if (this.again) {
        this.again = false;
        void this.refresh();
      }
    });
    return this.loading;
  }

  /** 走的是按视口取那一条（见文件头）。 */
  get skeletal(): boolean {
    return this.skel !== null;
  }

  /** 宿主的滚动容器滚了：按视口取时物化视口里的占位，建了新卡才把远处的交回占位（同独立查看窗）。 */
  onScroll(): void {
    const sk = this.skel;
    if (sk && sk.view.fillVisible() > 0) sk.view.release();
  }

  private async pull(): Promise<void> {
    if (this.skel) return this.grow(this.skel);
    const load = this.deps.load ?? ((from: number) => loadRunPage(this.deps.origin, this.deps.parent, this.deps.which, from));
    try {
      for (let i = 0; i < RUN_PAGES_PER_REFRESH; i++) {
        const page = await load(this.end);
        this.errorEl?.remove();
        this.errorEl = null;
        if (this.end === 0) this.body.replaceChildren(); // 第一页到了：摘掉「正在读」
        if (this.end === 0 && this.deps.scrollEl && !this.skelAsked) {
          this.skelAsked = true;
          if (await this.trySkeleton(page.path, this.deps.scrollEl)) return;
        }
        this.path = page.path;
        this.end = page.end;
        this.askBranch(page.path);
        for (const row of page.rows) {
          const root = this.deps.enhanceRoot;
          // 与主窗口同一张卡：过程里的几步一条记录一张（`buildStepsCard`），不并组。
          const el = this.cardOf(row.record);
          if (el) {
            this.body.appendChild(el);
            if (root) observeForEnhance(el, root);
          }
          if (row.rid !== undefined) this.deps.onRecord?.(row.rid);
        }
        this.folder.rebuildNow();
        if (!page.more) return;
      }
    } catch (e) {
      this.folder.rebuildNow();
      // 读失败只在尾巴上说一句：之前画出来的留着，下次从读到的地方接着读（运行表再到 / 再展开都会再读）。
      if (this.end === 0 && !this.skel) this.body.replaceChildren();
      this.sayFailed(e);
    }
  }

  /**
   * 头一页读到了那份记录的路径：问它的骨架索引，要得到 ⇒ 整份画成占位、首屏取尾巴，往后照视口取（回 `true`）；
   * 要不到（读不出 · 抛错）⇒ 回 `false`，照按页续读。
   */
  private async trySkeleton(path: string, scrollEl: HTMLElement): Promise<boolean> {
    let got: ReturnType<typeof ledgerFromIndex>;
    let end = 0;
    try {
      const res = await readSessionIndex(this.deps.origin, path, 0);
      got = ledgerFromIndex(res);
      end = res.end;
    } catch (e) {
      console.warn("[run-timeline] 骨架索引没要到（按页续读）：", e);
      return false;
    }
    if (!got.ok) return false;
    const ledger = got.ledger;
    this.path = path;
    this.askBranch(path);
    // 卡按行号排进这一段（不是整条消息流）：插在时间线自己的孩子里，结束线等宿主的东西照旧在它后面。
    const body = this.body;
    const host = {
      contentElement: body,
      insertNode(node: HTMLElement, anchor: HTMLElement | null): void {
        if (anchor && body.contains(anchor) && anchor.parentElement) anchor.parentElement.insertBefore(node, anchor);
        else body.appendChild(node);
      },
    } as unknown as MessageStream;
    const timeline = new RecordTimeline(host);
    const drawn = new Set<number>();
    const view: SkeletonView = new SkeletonView(ledger, scrollEl, timeline, {
      materialize: (lo, hi) => this.materialize(lo, hi),
      released: (ranges, cards) => {
        for (const [a, b] of ranges) for (let q = a; q < b; q++) drawn.delete(q);
        this.deps.forget?.(cards);
        this.folder.rebuildNow();
      },
    });
    this.skel = { view, timeline, path, indexEnd: end, drawn };
    view.attachGaps([[ledger.base, ledger.endSeq]]);
    if (this.deps.startAt?.() === "head") view.ensureRange(ledger.base, Math.min(ledger.endSeq, ledger.base + SKELETON_FIRST_ROWS));
    else view.ensureRange(Math.max(ledger.base, ledger.endSeq - SKELETON_FIRST_ROWS), ledger.endSeq);
    return true;
  }

  /** 骨架交来 `[lo, hi)`：按索引里的字节边界取要建卡的那几段，落地按行号插进这一段（视口钉住）；取不到 ⇒ 放回占位、尾巴上说一句。 */
  private materialize(lo: number, hi: number): Array<[number, number]> {
    const sk = this.skel;
    if (!sk) return [];
    const runs = rowRuns(sk.view.ledger, lo, hi, (q) => sk.drawn.has(q));
    for (const run of runs) {
      void readRange(this.deps.origin, sk.path, run.offset, run.until, run.a).then(
        (rows) => {
          if (this.skel !== sk) return;
          sk.view.landed(run.a, run.b, () => this.draw(sk, rows));
          this.errorEl?.remove();
          this.errorEl = null;
          this.deps.landed?.();
        },
        (e: unknown) => {
          if (this.skel !== sk) return;
          sk.view.failed(run.a, run.b);
          this.sayFailed(e);
        },
      );
    }
    return runs.map(({ a, b }) => [a, b]);
  }

  /** 取回的几行画进这一段（按行号插；画过的跳过），再重折。 */
  private draw(sk: Skeleton, rows: readonly JsonlLinePayload[]): void {
    const fresh = rows.filter((p) => !sk.drawn.has(p.seq));
    if (fresh.length === 0) return;
    // 二分插入只能在摊平的 DOM 上做：邻居若已被折叠层收编，insertBefore 会出错 ⇒ 先摊平，批后重折。
    this.folder.unwrapAll();
    const root = this.deps.enhanceRoot;
    try {
      for (const p of fresh) {
        sk.drawn.add(p.seq);
        let el: HTMLElement | null;
        try {
          el = this.cardOf(p.record);
        } catch (e) {
          // 一条画不出来不连累这一批别的行（记成画过：不反复取）；原因进日志。
          console.error("[run-timeline] 这一条画不出来：", p.seq, e);
          continue;
        }
        if (!el) continue;
        sk.timeline.insert({ seq: p.seq, element: el, kind: "card" });
        if (root) observeForEnhance(el, root);
      }
      for (const el of this.deps.afterDraw?.() ?? []) sk.timeline.removeByElement(el);
    } finally {
      this.folder.rebuildNow();
    }
  }

  /** 走骨架时 `refresh`：从索引读到的字节往后再问一次，新长的那一截接成占位；人在离底一屏以内就取那一截。 */
  private async grow(sk: Skeleton): Promise<void> {
    let res: Awaited<ReturnType<typeof readSessionIndex>>;
    try {
      res = await readSessionIndex(this.deps.origin, sk.path, sk.indexEnd);
    } catch (e) {
      this.sayFailed(e, "index");
      return;
    }
    if (this.skel !== sk || !res.available) return;
    if (this.errorFrom === "index") {
      this.errorEl?.remove(); // 索引问得到了：上一回问索引没成的那一句摘掉（取正文没成的那一句等那一段取到再摘）
      this.errorEl = null;
    }
    if (res.pages.length === 0) return;
    const ledger = sk.view.ledger;
    const from = ledger.endSeq;
    ledger.append(res.pages);
    sk.indexEnd = res.end;
    if (ledger.endSeq <= from) return;
    sk.view.attachGaps([[from, ledger.endSeq]]);
    const el = this.deps.scrollEl!;
    if (el.scrollHeight - el.scrollTop - el.clientHeight <= el.clientHeight) sk.view.ensureRange(from, ledger.endSeq);
  }

  /** 一条记录 ⇒ 一张卡（过程里的几步一条记录一张，不并组；不画的 ⇒ `null`）。 */
  private cardOf(rec: LineRecord): HTMLElement | null {
    const r = this.deps.render(rec);
    const el = r.kind === "card" ? r.element : r.kind === "steps" ? buildStepsCard(r.units) : null;
    if (el) markCardId(el, rec);
    return el;
  }

  /** 读失败：尾巴上说一句（之前画出来的留着）。 */
  private sayFailed(e: unknown, from: "index" | "read" = "read"): void {
    this.errorFrom = from;
    this.errorEl?.remove();
    const err = document.createElement("div");
    err.className = "block-agent-error";
    sayFailure(err, copyText("runs.timeline.failed"), e);
    // 走骨架时卡与占位按行号排在这一段里，那一句不夹进去：挂在这一段后面、活卡前面。
    if (this.skel) this.body.after(err);
    else this.body.appendChild(err);
    this.errorEl = err;
  }

  /** 那份记录的主线外清单：第一页到了问一次，到了就按它折（读不到 ⇒ 不折）。 */
  private askBranch(path: string): void {
    if (this.branchAsked) return;
    this.branchAsked = true;
    const ask = this.deps.branch ?? ((p: string) => readBranch(this.deps.origin, p));
    void ask(path).then(
      (list) => this.folder.setList(list),
      (e: unknown) => console.warn("[run-timeline] 主线外清单没读到（不折）：", e),
    );
  }
}
