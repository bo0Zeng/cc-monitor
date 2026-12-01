/**
 * 实时流视图：每个 tab 的那条流怎么建、怎么按 seq 门控建卡，尾部窗口 / 骨架 / 上翻补批 / 哨兵 / 大纲，重放批的开与收。
 *
 * 会话状态全在 `TabStore`（同一个实例）；要别处做的事经 `TabStreamHost`：按偏移取回的历史行走 `onLine` 全套 ·
 * 刷 tab 栏（立即 / 帧末合批）· 应用 ai-title · 真用户输入上屏时的自动跟随 · 起分叉出来的新会话。
 */
import { speakerNameOf } from "../../agent-profile";
import { applyNotices } from "./record/cards/speaker-bar";
import type { NoticeRun } from "../../generated/sessions/NoticeRun";
import { applyRetries } from "./record/cards/api-error";
import { paintWaiting } from "./record/cards/step-line";
import { needsOf, stepOf, waitedOf } from "./session-face";
import type { SessionFacts } from "./session-reads";
import type { FactsChange } from "./tab-session-facts";
import { MessageStream } from "./record/stream";
import { forgetDetached, reconcilePendingToolResults, type RenderContext } from "./record/cards";
import { BranchFolder, type BranchList } from "./record/branch-fold";
import { attachBranchButton } from "./record/branch-button"; // 实时会话的分叉入口
import type { JsonlLinePayload } from "../../events";
import { RecordTimeline } from "./record/record-timeline";
import { SeqSet, TailWindow, type SkeletonLedger, type TakeBudget } from "./record/live-window";
import { HeightRefiner, workerMeasure } from "./record/height-refiner";
// 〔骨架〕骨架层（占位 ＋ 只物化可见区）。接入点全部带「骨架」字样，搜得到。
import { SkeletonView, ledgerFromIndex, rowRuns } from "./record/skeleton-view";
import { BodyCache } from "./record/body-cache";
import { eagerBodyChars, setInjectedShown } from "./record/height-estimate";
// 「大纲」与历史查看器共用同一份界面与跳转；清单问后端要（`OutlineSource`）。
// 大纲在会话内查找面板里（`SessionFindPanel`：搜索 / 大纲两个模式，跳只有一个住址）。
import type { JumpResult, JumpTarget } from "./record/views/user-input-panel";
import { OutlineSource, outlineSeedFromIndex } from "./record/views/outline-source";
import { SessionFindPanel } from "./history/views/session-find";
import { TurnFold, injectedShownDefault, processExpandedDefault, setInjectedShownDefault, setProcessExpandedDefault } from "./record/turn-fold";
import { TurnRail } from "./record/turn-rail";
import { dispatcher, KeybindingDispatcher } from "../../keybindings/registry";
import type { MenuItem } from "../../kit/menu";
// 实时窗口 import 历史查看器（方向别扭，不是惯例）：共用的只有 `revealCard`（找卡 → 展开 → 滚，两条路的卡由同一份渲染器建）。
import { revealCard } from "./record/views/session-viewer";
import {
  renderContentRecord,
  routeMeta,
  type StreamSink,
} from "./record/render-stream-record";
import { releaseEnhanceRoot } from "./record/render";
import { remaining } from "../../../../comms/inward/chan";
import { budgetWithin } from "../../ipc/chan-caller";
import { findInSession, readSessionIndex } from "./session-reads";
import { readLines, readRange } from "./record/record-reads";
import type { Tab } from "./tab-model";
import type { TabStore } from "./tab-store";
import { ColdReads, IdleSlot } from "./tab-cold-reads";
import { noteColdFilled, noteHistoryArrived, noteHistoryFed } from "./startup-perf";
import { copyText } from "../../copy-table";

/** 只问「这条是不是 meta」、不喂任何账的空 sink（骨架按偏移取回**见过**的行时用）。 */

/** 流视图要宿主做的六件事（全是回调；状态本身在 `TabStore`）。 */
export interface TabStreamHost {
  /** 按偏移取回的「没见过」的历史行：走 `onLine` 全套（去重、旁路记账、门控）。 */
  onLine(payload: JsonlLinePayload): void;
  /** 真用户输入上屏 ⇒ 自动跟随（路由那一半）。 */
  userActive(sessionId: string): void;
  /** 分叉产出新会话文件之后 —— 起它。 */
  /** 从这条消息处分叉：开起新会话框的分叉那一形。 */
  forkFrom(tab: Tab, uuid: string): void;
  /** 这个会话的运行表里那个运行叫什么（agent 来话的事件条起名用；表里没有 ⇒ `undefined`，用来话自带的名字）。 */
  runLabelOf(sid: string, run: string): string | undefined;
  /** 一张派出卡刚建出来：照这个会话此刻的运行表标它（状态 · 窗口已开）。 */
  markNewRunCard(sid: string, tool: string, card: HTMLElement): void;
}

/**
 * 一个 tab 建卡用的上下文（实时那一路三处共用：一行一行进 · 成批进 · 批末对账早到的结果）。`lazy` ＝ 走惰性高亮。
 */
export function tabRenderContext(tab: Tab, host: Pick<TabStreamHost, "runLabelOf" | "markNewRunCard">, lazy: boolean): RenderContext {
  const n = needsOf(tab);
  return {
    parentPath: tab.parentPath,
    origin: tab.origin,
    toolUseNames: tab.toolUseNames,
    toolUseElements: tab.toolUseElements,
    runCards: tab.runCards,
    pendingToolResults: tab.pendingToolResults,
    // 在等你的那一步建出来就画成「在等你」（脸上那一份，`needsOf`；已等照脸上会走的那一截）
    needs: n && { kind: n.kind, call: n.call, waited: waitedOf(tab, Date.now()) },
    stepWait: (call) => stepOf(tab, call) ?? undefined,
    retryRun: (id) => tab.retries.get(id),
    runLabelOf: (run) => host.runLabelOf(tab.sessionId, run),
    onRunCard: (tool, card) => host.markNewRunCard(tab.sessionId, tool, card),
    // 出口省掉的正文展开那一下按骨架偏移取回那一行全文（查看器那一路同一处 `readRecordById`）。
    fullRecord: tab.fullRecord,
    lazy,
    // 标签页里人说的那一句能就地编辑（`said-edit.ts`）；查看器 · 子运行窗不给。
    editSaid: { sid: tab.sessionId },
  };
}

/**
 * 一个 tab 的**渲染那一半**（`mountTabDom` 整份建出来、写进 `Tab`）：流 · 时间线 · 折叠层 · 去重集合 · 尾部窗口账本 · 骨架 ·
 * 批期缓冲 · 大纲 · 按轮折叠 · 刻度 · 工具卡的挂点。这几格只有本文件读写 —— 组装根与别的 `tab-*` 只调本类的方法
 * （判据 `tabs-split-graph.vitest.ts`「渲染那一半只经流视图」）。
 */
export type TabStreamDom = Pick<
  Tab,
  | "streamEl"
  | "stream"
  | "branchFolder"
  | "timeline"
  | "inputsEl"
  | "inputsPanel"
  | "outline"
  | "turnFold"
  | "turnRail"
  | "seenSeqs"
  | "window"
  | "skeleton"
  | "skeletonFetch"
  | "midBatchBuffer"
  | "fillHandler"
  | "toolUseElements"
  | "pendingToolResults"
>;

/** 没接骨架的 tab 至多留几张建过的卡（超了离视口远的那一截交回尾部窗口，往上翻照补批补回来）。 */
export const BUILT_CARDS_CAP = 2000;

export class TabStreamView {
  /**
   * 冷开（没建过卡的 tab）从尾部窗口一截建几条：自下而上一截一截建，建到 [`coldFilled`] 为止 ——
   * 只建视口那一截，更早的接上骨架之后照账本补可见区（折着的过程扣掉）。
   */
  private static readonly COLD_CHUNK = 20;
  /** `materializeUntilFilled` 一次同步调用最多建几截（不是「到此为止」：没满就下一帧接着补）。 */
  private static readonly MATERIALIZE_ROUNDS_PER_CALL = 8;
  /** 上翻补批的批量 / 触发距离 */
  private static readonly FILL_BATCH = 200;
  /**
   * 一批（物化尾段 / 上翻补批）的第二道闸：急路要当场物化的正文字符（`eagerBodyChars`）。
   * 64 Ki 字符：常态批碰不到它，只截长尾批（一条几百 KB 正文的 assistant 就是一整批）。截下来的下一帧接着补（`materializeUntilFilled` / `fillAbove` 的 rAF 自链）。
   */
  private static readonly BATCH_BODY_CHARS = 64 * 1024;
  private static readonly BATCH_BUDGET: TakeBudget = {
    weight: (p) => eagerBodyChars(p.record),
    max: TabStreamView.BATCH_BODY_CHARS,
  };
  private static readonly TOP_TRIGGER_PX = 800;
  /**
   * 切进来之后在眼前停多久才算「停下来看」（ms）：到点才要骨架索引 / 接骨架 / 刷大纲。
   * 150：比键盘自动重复（30–40 ms 一下）与连点（台架 200 ms 一下的那一串也会停够）长、比人能察觉的延迟短 ——
   * 首屏是已建好的尾巴，索引只管往上翻的占位，晚 150 ms 到看不出来。
   */
  private static readonly STAY_MS = 150;
  /**
   * 往上翻那一问的期限：60 秒 —— 与它上一个住址（monitor `frame_query::PAGE_BUDGET`，
   * 一次 `read_session_lines` 各拿一份）同值。一件一问。
   */
  private static readonly BELOW_BUDGET_MS = 60_000;
  /**
   * 会话流丢格之后「往后补到末尾」那一**件**的总期限：120 秒（与
   * monitor 那一侧读整段 `frame_query::READ_LINES_BUDGET` 同值）。
   * 开头造一次，之后每一问交剩下的（`remaining`）—— 每页各拿一整份的话，遇上一页一页慢慢吐的对端停不下来。
   */
  private static readonly GAP_FILL_BUDGET_MS = 120_000;
  /** 补批防重入（补偿测量期间嵌套触发会算错差值） */
  private renderingFill = false;
  /** 每个 tab 的查找面板（关 tab 时摘掉）。`Tab` 上挂的是它的两半：`inputsEl`（整块）与 `inputsPanel`（大纲）。 */
  private readonly finds = new Map<string, SessionFindPanel>();
  /**
   * 每个 tab 在途的「按偏移取正文」（`fetchMissingRows` 发的那几趟）。
   * 「跳」要等它们落完再找卡 —— 骨架接上之后，没物化的那段正文多半不在前端账本里（`keepHighest`），
   * `ensure` 只是把取正文的请求发出去，同步那一下去找卡必然落空。
   */
  private readonly rangeFetches = new WeakMap<Tab, Set<Promise<void>>>();
  /** 每个 tab 的卡正文缓存（`body-cache.ts`）：建卡时顺手放、预取回来的放；物化 · 交回尾部窗口时从这里拿。关 tab 清。 */
  private readonly bodies = new WeakMap<Tab, BodyCache>();
  /** 每个 tab 在途的预取（seq 半开区间）：同一段不取两遍。 */
  private readonly prefetching = new WeakMap<Tab, Array<readonly [number, number]>>();
  /**
   * 索引回来时 tab 已经切走了 ⇒ 不在后台接骨架，账本停在这里，切回来的下一帧再接（`activate`）。
   * 接骨架要插占位、量几何、补可见区 —— 在收起的 tab 里做是白干还逼排版；快速连切时一串旧切换的活全堆在后面。
   */
  private readonly parkedSkeletons = new WeakMap<Tab, SkeletonLedger>();
  /** 〔骨架〕每个 tab 的索引拉到了哪个字节（下一次续传从这里接；`restartTail` 把它连同账本交给新的一代）。 */
  private readonly indexEnds = new WeakMap<Tab, number>();
  /** 〔骨架〕正文重来时从上一代接过来的账本与它的末字节：要骨架时从这里续，不从 0 再要（`restartTail`）。 */
  private readonly carriedSkeletons = new WeakMap<Tab, { ledger: SkeletonLedger; end: number }>();
  /** 〔骨架〕每个 tab 见过的、带末字节的最老那一行（行号 · 末字节）：尾段那一截的索引从它之后要（`requestTailSkeleton`）。 */
  private readonly tailAnchors = new WeakMap<Tab, { seq: number; end: number }>();
  /** 最近一份会话事实里的通知组（`factsLanded` 记下）：后来才建出来的通知卡（上翻补批 · 实时）照它再摆一遍。 */
  private readonly notices = new WeakMap<Tab, readonly NoticeRun[]>();
  /** 〔骨架〕账本续到末尾那一趟在途的 tab（同一个 tab 同时只续一趟，`extendIndex`）。 */
  private readonly extending = new WeakSet<Tab>();
  /** 每个 tab 的第一趟会话事实 ＋ 轮次什么时候问（当前的先、后台的空闲时一个一个，`tab-cold-reads.ts`）。 */
  private readonly cold: ColdReads;

  constructor(
    private readonly store: TabStore,
    private readonly streamRootEl: HTMLElement,
    private readonly host: TabStreamHost,
    /** 第二级估高（Worker 精算）；环境里没有 Worker 时它自己不开。 */
    private readonly refiner: HeightRefiner = new HeightRefiner(workerMeasure()),
    /** 没接骨架的 tab 至多留几张建过的卡（判据在 jsdom 里用小一点的数，几千张卡的 DOM 在那里慢）。 */
    private readonly builtCap: number = BUILT_CARDS_CAP,
  ) {
    this.cold = new ColdReads(store);
    this.applyInjected(injectedShownDefault()); // 「显示系统注入」这扇窗上次的样子
  }

  /** 视口上下几屏之内的占位行交第二级（「窗口附近上下各 N 屏优先精算」）。 */
  private static readonly REFINE_SCREENS = 2;
  /** 一趟最多精算几行（视口里估高荒谬地偏小时，一屏装下几千行也只交这么多）。 */
  private static readonly REFINE_MAX_ROWS = 200;
  /** 每个骨架问过第二级的行（问过就不再问：排不出 / 不值得精算的也不重问）与在途标记。 */
  private readonly refineAsked = new WeakMap<SkeletonView, Set<number>>();
  private readonly refining = new WeakSet<SkeletonView>();

  /**
   * 〔「列宽变化只重算已精算过的」〕「列宽变了」：消息流尺寸变了（`MessageStream.onViewportResize`）时
   * 现量这一列（`.stream-content`）有多宽，与骨架账本当前那一列差出 1px ⇒ 账本按新列宽重估、占位改高（`SkeletonView.relayout`），
   * 作废的精算行重交第二级。量不到宽（tab 还没布局）⇒ 不动。
   */
  private relayoutOnColumnChange(tab: Tab): void {
    const sk = tab.skeleton;
    if (!sk) return;
    const w = tab.stream.contentElement.getBoundingClientRect().width;
    if (w > 0 && sk.relayout(w)) {
      this.refineNearby(tab);
      this.settleLayoutLater(sk);
    }
  }

  /** 改列宽之后远处还没按新列宽估的行：空闲时一段一段补（每段至多这么多行）。 */
  private static readonly SETTLE_ROWS = 20_000;
  /** 等着补估的骨架（先来先补）与它们共用的那一个空闲回调位子。 */
  private settling: SkeletonView[] = [];
  private readonly settleSlot = new IdleSlot();
  private settleScheduled = false;

  /** 这个骨架改过列宽、远处还有没估的 ⇒ 排进空闲补估（同一个已排着的不重复排）。 */
  private settleLayoutLater(sk: SkeletonView): void {
    if (!this.settling.includes(sk)) this.settling.push(sk);
    if (this.settleScheduled) return;
    this.settleScheduled = true;
    this.settleSlot.schedule(() => this.settleStep(), 16);
  }

  private settleStep(): void {
    this.settleScheduled = false;
    if (!this.settling[0]!.settleLayout(TabStreamView.SETTLE_ROWS)) this.settling.shift();
    if (this.settling.length > 0) {
      this.settleScheduled = true;
      this.settleSlot.schedule(() => this.settleStep(), 16);
    }
  }

  /**
   * 〔第二级「按需 ＋ 后台」〕视口上下 `REFINE_SCREENS` 屏之内还在占位里、没精算过的行：
   * 正文先从账本借（不出账），没有的按索引字节边界取一次（与 `fetchMissingRows` 同一条命令，回来的只交 Worker、不建卡），
   * 交 `HeightRefiner`，回来换进账本、占位改高（视口钉住）。一个骨架同时只一趟。
   */
  private refineNearby(tab: Tab): void {
    const sk = tab.skeleton;
    if (!sk || !this.refiner.enabled || this.refining.has(sk) || !tab.parentPath) return;
    let asked = this.refineAsked.get(sk);
    if (!asked) this.refineAsked.set(sk, (asked = new Set()));
    // 列宽变了作废的精算行排在前面（不论离视口多远）；一趟交不完的留在骨架里等下一趟
    const stale = sk.takeStale(TabStreamView.REFINE_MAX_ROWS);
    const mine = new Set(stale);
    const fresh = sk.nearbyUnrefined(TabStreamView.REFINE_SCREENS).filter((s) => !asked!.has(s) && !mine.has(s));
    const want = [...stale, ...fresh];
    if (want.length === 0) return;
    const seqs = new Set(want.slice(0, TabStreamView.REFINE_MAX_ROWS));
    for (const s of seqs) asked.add(s);
    const taken = [...seqs];
    const known = tab.window.peekSeqs(seqs);
    for (const p of known) seqs.delete(p.seq);
    const runs: Array<[number, number]> = [];
    for (const s of [...seqs].sort((a, b) => a - b)) {
      if (sk.ledger.factsOf(s)!.dr !== "card") continue;
      const last = runs[runs.length - 1];
      if (last && last[1] === s) last[1] = s + 1;
      else runs.push([s, s + 1]);
    }
    const origin = tab.origin;
    const jsonlPath = tab.parentPath;
    this.refining.add(sk);
    const fetched = runs.map(([a, b]) => {
      const first = sk.ledger.factsOf(a)!;
      const lastRow = sk.ledger.factsOf(b - 1)!;
      return readRange(origin, jsonlPath, first.o, lastRow.o + lastRow.n, a).catch((): JsonlLinePayload[] => []);
    });
    void Promise.all(fetched)
      .then((pages) => {
        if (this.store.tabs.get(tab.sessionId) !== tab || tab.skeleton !== sk) return;
        const rows = [...known, ...pages.flat()].map((p) => ({ seq: p.seq, rec: p.record }));
        return this.refiner.refine(sk, rows).then((applied) => {
          // 算的途中列宽变了 ⇒ 这一批作废，放回待重交
          if (!applied) sk.returnStale(taken);
        });
      })
      .catch((e: unknown) => console.warn(`[tabs] 第二级估高失败（${tab.sessionId.slice(0, 8)}）：`, e))
      .finally(() => {
        this.refining.delete(sk);
        // 还有待重交的（在途时列宽又变了 / 一趟没交完）⇒ 接着交
        if (sk.staleCount > 0 && this.store.tabs.get(tab.sessionId) === tab && tab.skeleton === sk) this.refineNearby(tab);
      });
  }

  /**
   * 建一个 tab 的流 DOM：`.stream` 容器 ＋ 消息流 ＋ 折叠层 ＋ 时间线 ＋ 查找面板（含大纲）与大纲的数据源。
   * 重放期建的新 tab 顺带进 batch 模式。原是 `ensureTab` 里的一段（逐字）。
   */
  mountTabDom(sessionId: string): TabStreamDom {
    const streamEl = document.createElement("div");
    streamEl.className = "stream"; // 默认 .stream 已含 visibility:hidden（见 styles.css）
    this.streamRootEl.appendChild(streamEl);

    const stream = new MessageStream(streamEl);
    stream.park(true); // 新建的 tab 先收着（`.stream` 默认收起），切进来时 `showOnly` 翻出
    const branchFolder = new BranchFolder(stream.contentElement);
    const timeline = new RecordTimeline(stream);

    // 本 tab 的查找面板：搜索 ／ 大纲两个模式，**跳只有一个住址**（`jumpInTab`）。宿主自己的三件事：
    // ① 怎么查 —— 问后端（经通道直接说帧命令 `history-find`，`session-reads.ts`），问的是这个 tab 的那份会话；
    // ② 怎么跳 —— 见 `jumpInTab`（没加载的那一段先取回来再跳）；
    // ③ 落空怎么说 —— 取回来了也找不到那张卡（被并进别的卡 / 渲染成空）。
    const find = new SessionFindPanel({
      search: async (query, includeTools, skip, scope) => {
        const t = this.store.tabs.get(sessionId);
        if (!t?.parentPath) {
          return { available: false, reason: copyText("tabStreamView.search.noFile"), hits: [], total: 0 };
        }
        return findInSession(t.origin, t.parentPath, query, includeTools, skip, scope);
      },
      jumpTo: (to, tool) => this.jumpInTab(sessionId, streamEl, to, tool),
      unjumpableHint: copyText("tabStreamView.search.notLoaded"),
    });
    this.finds.set(sessionId, find);
    const inputsEl = find.el;
    const inputsPanel = find.outline;
    this.streamRootEl.appendChild(inputsEl);
    // 大纲的数据源：路径可能要等首条行回填（骨架 tab），所以每次要的时候现取
    const outline = new OutlineSource(inputsPanel, () => {
      const t = this.store.tabs.get(sessionId);
      return t?.parentPath ? { origin: t.origin, jsonlPath: t.parentPath } : null;
    });
    // 按轮折叠：一轮的边界与结论问后端（`history-turns`），路径同大纲每次现取；占位里有没有下一轮开头问这个 tab 的骨架。
    const turnFold = new TurnFold(
      stream.contentElement,
      streamEl,
      () => {
        const t = this.store.tabs.get(sessionId);
        return t?.parentPath ? { origin: t.origin, jsonlPath: t.parentPath } : null;
      },
      undefined,
      () => this.store.tabs.get(sessionId)?.skeleton ?? null,
    );
    // 轮次刻度：同一份轮；跳与查找 / 大纲同一个住址（`jumpInTab`）。挂在流外（不随流滚），随 tab 同进同出。
    const turnRail = new TurnRail(streamEl, stream.contentElement, {
      turns: () => turnFold.all,
      waiting: () => {
        const t = this.store.tabs.get(sessionId);
        return t !== undefined && needsOf(t) !== null;
      },
      speaker: () => speakerNameOf(this.store.tabs.get(sessionId)?.agent ?? null),
      // 刻度跳不过去（那一段还取不回来：骨架没接上、`jumpInTab` 已经踢了一次要骨架）⇒ 这一下就算了，再点多半已接上。
      // 不能让它成一条没人接的 rejection：全局兜底会把整条状态栏换成一行「REJ: …」。
      jump: (to) => void Promise.resolve(this.jumpInTab(sessionId, streamEl, to)).catch(() => undefined),
      inFront: () => this.store.activeId === sessionId,
    });
    turnFold.onTurns = () => {
      turnRail.render();
      // 轮次落地、过程藏掉之后视口可能露出占位（没有 scroll 事件来叫）⇒ 当前的那一个补一次可见区
      if (this.store.activeId === sessionId) this.fillSkeleton(this.store.tabs.get(sessionId));
    };
    this.streamRootEl.appendChild(turnRail.el);
    return {
      streamEl,
      stream,
      branchFolder,
      timeline,
      inputsEl,
      inputsPanel,
      outline,
      turnFold,
      turnRail,
      seenSeqs: new SeqSet(),
      window: new TailWindow(),
      skeleton: null,
      skeletonFetch: "idle",
      midBatchBuffer: [],
      fillHandler: null,
      toolUseElements: new Map(),
      pendingToolResults: new Map(),
    };
  }

  /** 〔骨架〕补可见区：建了新卡才交回远处的（建卡这一下本来就要排版；没建的不量卡），视口附近的占位行交第二级精算。 */
  private fillSkeleton(t: Tab | undefined): void {
    if (!t?.skeleton) return;
    if (t.skeleton.fillVisible() > 0) t.skeleton.release();
    this.refineNearby(t);
  }

  /** 给刚建好的 tab 挂上翻补批的滚动监听与视口变大的补批（原是 `ensureTab` 里的一段，逐字）。 */
  wireTab(tab: Tab): void {
    const sessionId = tab.sessionId;
    const streamEl = tab.streamEl;
    const stream = tab.stream;
    // 上翻补批触发器（passive 只读滚动位置；handler 内判 active，后台 tab 的程序化滚动 / 尺寸变化不触发）
    const fillHandler = (): void => {
      if (this.store.activeId !== sessionId) return;
      const t = this.store.tabs.get(sessionId);
      // 〔骨架〕接上了 ⇒ 占位可能在任何位置（拖滚动条到中部），**每次滚动**都看一眼
      // 视口里有没有占位 —— 不能沿用「离顶 800px 内才补」那道门（那是尾部窗口单洞后缀的假设）
      if (t?.skeleton) {
        this.fillSkeleton(t);
        return;
      }
      if (t && t.streamEl.scrollTop <= TabStreamView.TOP_TRIGGER_PX) this.fillAbove(t);
      else if (t) this.capBuilt(t);
    };
    streamEl.addEventListener("scroll", fillHandler, { passive: true });
    streamEl.addEventListener("scroll", tab.turnRail.onScroll, { passive: true }); // 刻度上「当前」那一格
    tab.fillHandler = fillHandler;
    // ★ 步 3：**视口自己变大 ⇒ 重新补批。**
    //
    // `fillHandler` 挂在 scroll 上，而**不可滚的元素根本不产生 scroll 事件** ——
    // 把窗口从半屏拉到全屏时，多出来的那块空白之前没有任何入口去填。
    // `MessageStream` 那边现在也观察 `scrollEl`（见 stream.ts），这里是它的消费端。
    // ⚠ 三道门都不可少：① 只给 active tab 补（后台 tab 0×0 → 真实尺寸那一跳不是
    // 「用户拉窗口」）；② 账本空了不补；③ 已经满屏了不补（否则每次 RO 都白干一轮）。
    stream.onViewportResize = (): void => {
      // 列宽可能变了：骨架账本按新列宽重估（后台 tab 同样有布局宽，一并跟上）
      const cur = this.store.tabs.get(sessionId);
      if (cur) this.relayoutOnColumnChange(cur);
      cur?.turnRail.render(); // 列窄到 900 以下不出刻度
      if (this.store.activeId !== sessionId) return;
      const t = this.store.tabs.get(sessionId);
      if (!t || t.window.pendingCount === 0) return;
      // 〔骨架〕接上了 ⇒ 视口变大露出的是占位，只物化露出来的那段
      if (t.skeleton) {
        t.skeleton.fillVisible();
        return;
      }
      if (this.contentReachesBottom(t)) return;
      this.materializeUntilFilled(t);
      this.updateSentinel(t);
    };
  }

  /** 关 tab 时拆它的流 DOM、断大对象引用、摘监听（原是 `closeTab` 里的一段，逐字）。 */
  disposeTab(tab: Tab, keepFacts = false): void {
    releaseEnhanceRoot(tab.streamEl); // 本 tab 那一个 IO 断开
    tab.stream.dispose();
    tab.streamEl.remove();
    // 大纲跟着走（`reset` 也让在途那趟回来后不许回写）。
    // 查找面板是 `streamRootEl` 的直接子节点，不随 `streamEl.remove()` 一起走。
    tab.outline.reset();
    if (!keepFacts) tab.facts.reset(); // 会话事实同理：在途那趟回来后不许回写（正文重来、事实接着续的那一形不清）
    this.cold.drop(tab.sessionId); // 第一趟还排着的出队
    tab.streamEl.removeEventListener("scroll", tab.turnRail.onScroll);
    tab.turnRail.el.remove(); // 刻度挂在流外，不随 `streamEl.remove()` 一起走
    tab.turnFold.dispose(); // 按轮折叠：断观察、在途那趟作废
    this.finds.get(tab.sessionId)?.reset(); // 在途的查找作废、出弹层栈
    this.finds.delete(tab.sessionId);
    tab.inputsEl.remove();
    // 显式清 Map：释放对已卸载 DOM 节点的强引用，让 GC 可早回收
    // （Map 本身也会随 Tab 对象一起回收，但显式 clear 让 DOM 引用计数立即归零）
    tab.toolUseNames.clear();
    tab.toolUseElements.clear();
    tab.runCards.clear();
    tab.pendingToolResults.clear();
    tab.seenSeqs.clear();
    // 窗口账本与缓冲持整段历史 payload（大会话数十 MB 级）⇒ 断引用；摘 fill listener
    tab.window.dispose();
    this.bodies.get(tab)?.clear(); // 卡正文缓存同理
    this.bodies.delete(tab);
    tab.skeleton?.dispose(); // 〔骨架〕
    tab.skeleton = null;
    tab.midBatchBuffer = [];
    if (tab.fillHandler) tab.streamEl.removeEventListener("scroll", tab.fillHandler);
    tab.timeline.dispose();
    tab.branchFolder.dispose();
  }

  /**
   * 记录文件从头重读了（后端行号从 0 重数）⇒ 这个 tab 的内容整份重来：拆掉流 DOM 与全部账本
   * （时间线 · 去重集 · 尾部窗口 · 骨架 · 大纲 · 查找面板 · 会话事实），按新建的样子再装一份；身份 / 标题 / 状态 / 固定照留。
   * **换一个新的 `Tab` 对象进表**：在途那几趟（骨架索引 · 按偏移取正文 · 往下 / 往后补）回来时认的是「表里还是不是它」，
   * 认不出就自己作废 —— 旧的一代的行不会落进新的一代。
   */
  restartContent(old: Tab, keepFacts = false): Tab {
    const wasActive = this.store.activeId === old.sessionId;
    this.disposeTab(old, keepFacts);
    const tab: Tab = {
      ...old,
      ...this.mountTabDom(old.sessionId),
      toolUseNames: new Map(),
    };
    this.store.tabs.set(tab.sessionId, tab);
    this.wireTab(tab);
    if (wasActive) this.showOnly(tab.sessionId);
    return tab;
  }

  /**
   * **只重来正文那一半**（没在看了很久、缺得多：`catchUpTo`）：流 DOM · 去重集 · 尾部窗口 · 骨架视图照 `restartContent` 重建；
   * 已经拿过的四样接着续 —— 骨架账本（要骨架时从上次索引的末字节续到新的尾段之上，接之前照旧对拍 seq 空间）· 轮次（从还没收尾那一轮）·
   * 大纲（从上次的末端）· 会话事实（带上一份的令牌）。文件被截断 / 改写不走这里（后端出声 ⇒ `restartContent` 整份重来）。
   */
  private restartTail(old: Tab): Tab {
    // 只接了尾段那一截的账本不往下传（上面那一截不在里面）：新的一代照常要整份
    const whole = old.skeleton && old.skeleton.ledger.base === 0 ? old.skeleton.ledger : null;
    const ledger = whole ?? this.parkedSkeletons.get(old) ?? null;
    const end = this.indexEnds.get(old);
    const outline = old.outline.handoff(); // 在 `restartContent` 拆掉它之前取
    const tab = this.restartContent(old, true);
    tab.turnFold.adopt(old.turnFold);
    tab.outline.adopt(outline);
    if (ledger && end !== undefined) this.carriedSkeletons.set(tab, { ledger, end });
    return tab;
  }

  /** 切 tab：只让这一条流（连同它的查找面板）可见（原是 `switchTo` 开头那一段）。 */
  showOnly(sessionId: string): void {
    for (const [sid, t] of this.store.tabs) {
      // 收起的那一个只留视口那一截（收起之后几何不作数 ⇒ 在翻走之前交）
      // 账本只到上次索引的末尾：之后来的实时行认不到切点，这一次交不回 ⇒ 顺手续一截，下一次收起时交
      if (sid !== sessionId && t.streamEl.classList.contains("active") && t.skeleton) {
        t.skeleton.release(0);
        this.extendIndex(t);
      }
      t.streamEl.classList.toggle("active", sid === sessionId);
      t.stream.park(sid !== sessionId); // 收起期间几何不作数（`MessageStream.park`）
      // 面板与它那条流同进同出：漏掉的话所有 tab 的面板一起挂在屏幕上，点下去找的是别人的流。
      t.inputsEl.classList.toggle("active", sid === sessionId);
      // 切走的 tab 收起面板（出弹层栈）—— 不然 Esc 去关的是一块看不见的面板。
      if (sid !== sessionId) this.finds.get(sid)?.close();
      t.turnRail.el.classList.toggle("active", sid === sessionId);
      if (sid === sessionId) t.turnFold.flushStale(); // Ctrl+O 之后还没按新默认排过（后台只记了一笔）⇒ 当场排
      if (sid === sessionId) t.turnRail.shown(); // 收起期间没量过 ⇒ 下一帧量一次

    }
  }

  /**
   * Ctrl+F（动作 `session.find`）：当前 tab 的查找面板打开到「搜索」、焦点进输入框。
   * 没有 active tab ⇒ 什么都不做。
   */
  openFind(): void {
    const sid = this.store.activeId;
    if (sid === null) return;
    this.finds.get(sid)?.open("search");
  }

  /**
   * **跳（大纲行、查找命中行与轮次刻度共用这一个住址）**：
   * - 这条已经建了卡 ⇒ 直接找卡（`revealCard`）；
   * - 骨架接上了、还在占位里 ⇒ `ensure` 物化它附近那一段；账本里有的当场建卡，没有的按偏移取回（`fetchMissingRows`）——
   *   **等这个 tab 在途的取正文全部落完**再找卡；取失败 ⇒ reject 带原因（那一行写原因 ＋［重试］）；
   * - 骨架没接、还收在尾部窗口里 ⇒ 从它往下整段建卡（尾部窗口只认后缀），再找卡；
   * - 都不是（骨架还没到）⇒ 踢一次要骨架、reject「索引未就绪」（重试时多半已经接上）。
   * 等的期间 tab 被关掉 ⇒ 落空（`null`）。
   */
  private jumpInTab(sessionId: string, streamEl: HTMLElement, { uuid, line: seq }: JumpTarget, tool?: string): JumpResult {
    const tab = this.store.tabs.get(sessionId);
    if (!tab) return null;
    const sk = tab.skeleton;
    if (sk && sk.isPending(seq)) {
      sk.ensure(seq);
      const inflight = this.rangeFetches.get(tab);
      if (!inflight || inflight.size === 0) return revealCard(streamEl, uuid, tool);
      return Promise.allSettled([...inflight]).then((done) => {
        if (this.store.tabs.get(sessionId) !== tab) return null;
        const el = revealCard(streamEl, uuid, tool);
        const failed = done.find((r): r is PromiseRejectedResult => r.status === "rejected");
        if (!el && failed) throw failed.reason instanceof Error ? failed.reason : new Error(String(failed.reason));
        return el;
      });
    }
    const built = revealCard(streamEl, uuid, tool);
    if (built || sk) return built;
    const pending = tab.window.peek(tab.window.pendingCount);
    const at = pending.findIndex((p) => p.record.id === uuid);
    if (at >= 0) {
      this.renderPayloadsBatch(tab, tab.window.takeTail(pending.length - at));
      this.updateSentinel(tab);
      return revealCard(streamEl, uuid, tool);
    }
    this.requestSkeleton(tab);
    return Promise.reject(new Error(copyText("tabStreamView.search.notReady")));
  }

  /** 这个 tab 此刻还在眼前：是当前的、还是表里那一个（没被关掉 / 重来过）、它的流还挂在页上。排到后面的活到点先问这一句。 */
  private inFront(tab: Tab): boolean {
    return this.store.activeId === tab.sessionId && this.store.tabs.get(tab.sessionId) === tab && tab.streamEl.isConnected;
  }

  /** 切进来的 tab：物化 / 哨兵 / 骨架索引 / 大纲 / 不可滚时踢一次补批（原是 `switchTo` 中段，逐字）。 */
  activate(next: Tab): void {
    // 上次按行号往下问失败了的，切进来时允许再问一次（失败不自动重问，见 `BelowState` 头注）。
    next.window.retryBelow();
    // 命中 virgin tab（启动重放全收纳、还没建过卡）→ 同步物化尾段，免得切过去一片空白（有界循环补到一屏）。
    // 非 virgin tab 可能有滚动位置要保，走下面那一脚带补偿的 `fillAbove`。
    const virginFill = next.window.floorSeq === null && next.window.pendingCount > 0;
    if (virginFill) this.materializeUntilFilled(next);
    // 切入即刷新哨兵（非 virgin 但账本非空的 tab 也要见到「还有 N 条」）
    this.updateSentinel(next);
    // 〔骨架〕要索引 / 接上次停着的那一份 / 刷大纲：都是给「停下来看」的人准备的（索引那一问是后端整份读那个会话的记录文件，
    // 接骨架要插占位、量几何）—— 在眼前停住了（`STAY_MS`）才做；按住「下一个 tab」路过的一概不发、不接。
    // 调度：一次性 —— 停留判定：到点时还是它在眼前（没被下一下切走）才要索引 / 接骨架 / 刷大纲
    setTimeout(() => {
      if (!this.inFront(next)) return;
      const parked = this.parkedSkeletons.get(next);
      if (parked) {
        this.parkedSkeletons.delete(next);
        this.attachSkeleton(next, parked);
      }
      this.requestSkeleton(next); // 上面刚物化过尾段 ⇒ floor 已钉；要过的不重要
      this.extendIndex(next); // 接过骨架的：收起期间来的实时行进账本（收起时才交得回去）
      this.cold.toFront(next, { stay: true }); // 第一趟会话事实与轮次：停住的这一个插到最前（后台排着的等它落地）；要过的再问失败不算进上限
      if (next.outline.needsFetch) this.refreshOutline(next); // 大纲：有新行才要
    }, TabStreamView.STAY_MS);
    // 账本有余却没满一屏的 tab 没有补批入口（不可滚的元素不产生 scroll 事件）⇒ 切入时踢一次，rAF 自链接管到满或账尽。
    // 账本空了但下面可能还有（`wantsBelow`）同样踢。「满没满」问真实布局（`contentReachesBottom`），不只看 `scrollHeight`（掺着估值）。
    // 刚为 virgin tab 跑过 `materializeUntilFilled`、账本还有余的不再踢：它补不满时自己排了下一帧的接续（一次同步调用要有界）。
    // 「满没满」要读几何 ⇒ 挪到下一帧再问：同步段里一读，浏览器就得当场把刚翻出来的整个 tab 样式与布局算完（点击处理被拖长、这一帧更晚画出来）；
    // 下一帧的回调里读，排的就是那一帧本来要排的那一份。期间又切走（`activeId` 守卫）⇒ 不补。
    // 〔骨架〕收起时只留了视口那一截（`showOnly`），切回来没有 scroll 事件来叫 ⇒ 下一帧补一次可见区（同上：同步段不读几何）。
    if (next.skeleton) {
      // 调度：一次性 —— 切进来的下一帧补一次骨架的可见区
      requestAnimationFrame(() => {
        if (this.inFront(next)) this.fillSkeleton(next);
      });
    }
    const continuing = virginFill && next.window.pendingCount > 0;
    if (!continuing && (next.window.pendingCount > 0 || next.window.wantsBelow)) {
      // 调度：一次性 —— 切进来的下一帧问一次满没满，没满踢一脚补批（之后由补批自己的 rAF 自链接管）
      requestAnimationFrame(() => {
        if (!this.inFront(next)) return;
        const el = next.streamEl;
        if (el.scrollHeight - el.clientHeight <= 1 || !this.contentReachesBottom(next)) this.fillAbove(next);
      });
    }
  }

  /**
   * 重放批结束：逐 tab 挂批期缓冲、折叠层 flush、孤儿 tool_result 对账；当前 tab 补到一屏，
   * 后台 tab 只进账本、一张卡不建（切进来时冷开只建视口那一截；看不见的 tab 提前建满只让常驻跟着胀）。返回当前 tab。
   */
  batchEnd(): Tab | undefined {
    for (const t of this.store.tabs.values()) {
      // 先把批期缓冲的中部插入一次挂载（内含 unwrapAll / rebuildNow），再按清单重折 / reconcile
      this.flushMidBatchBuffer(t);
      t.branchFolder.rebuildNow();
      // 切块场景下，老块的 tool_use 现在已渲染 → 重试匹配早到的 fallback result
      const ctx = tabRenderContext(t, this.host, this.store.inBatch);
      // 孤儿卡出 DOM 的同时出账，防悬空锚点
      for (const el of reconcilePendingToolResults(ctx)) t.timeline.removeByElement(el);
    }
    // active tab 不足一屏（或还是 virgin）→ 立即物化到可见。
    const active = this.store.activeId !== null ? this.store.tabs.get(this.store.activeId) : undefined;
    if (active && active.window.pendingCount > 0) {
      // 步 3：「够不够一屏」改读**真实布局**（见 `contentReachesBottom` 的头注）。
      const notFilled = !this.contentReachesBottom(active);
      if (active.window.floorSeq === null || notFilled) {
        this.materializeUntilFilled(active);
        active.stream.scrollToBottom();
      }
    }
    // active tab 没走物化分支（尾块已可滚）时也要挂哨兵
    if (active) this.updateSentinel(active);
    // 〔骨架〕active tab 此刻一定有渲染后缀了 ⇒ 要索引（在途/要过就不重复）
    if (active) this.requestSkeleton(active);
    if (active?.outline.needsFetch) this.refreshOutline(active); // 大纲
    // 会话事实与按轮折叠：当前 tab 当场要；其余的 —— 要过第一趟的照旧续读（只读新写的一截），
    // 没要过的（F5 之后每个都是：后端要从头扫）排在当前那一趟落地之后、空闲时一个一个要（`tab-cold-reads.ts`）。
    if (active) this.cold.toFront(active);
    for (const t of this.store.tabs.values()) if (t !== active) this.cold.later(t);
    return active;
  }

  /**
   * 一条已经过了去重、事实也记过了的记录：喂 meta / 分支账，按 seq 门控决定建卡还是收纳，
   * 建卡了而不是当前 tab ⇒ 未读 ＋1（帧末合批刷徽标）。原是 `onLine` 的后半（逐字）。
   */
  ingest(tab: Tab, payload: JsonlLinePayload): void {
    const sink: StreamSink = {
      timeline: tab.timeline,
      onRealUserInput: (sid: string) => {
        this.host.userActive(sid);
        this.refreshOutline(tab); // 真用户输入上屏 ⇒ 大纲要新的一截
      },
      enhanceRoot: this.store.inBatch ? tab.streamEl : null, // 批期 lazy ⇒ 交本 tab 的滚动容器
      // 实时会话也挂「从这一轮分叉」按钮（本机远端都挂，两条路都只要 sid）；按钮本体是共享组件。
      onCardRendered: (el, rec) => {
        if (rec.t !== "said" && rec.t !== "reply") return;
        attachBranchButton(el, {
          uuid: rec.id,
          onFork: (uuid) => this.host.forkFrom(tab, uuid),
        });
        // 落下一条收场通知：先照手上那一份摆，组头跟着新的那条走 ⇒ 再要一份会话事实（同别处的排法，只排一趟）。
        if (rec.t === "said" && rec.who.speaker.kind === "taskNotification") {
          applyNotices(tab.streamEl, this.notices.get(tab) ?? []);
          if (!this.store.inBatch) this.wantFacts(tab);
        }
      },
    };

    // 标题记录不建卡（routeMeta 是两条路共用的一份）。它也进正文缓存（很小）：建过的卡交回尾部窗口时，那一截见过的行要整段都在手上（`capBuilt`）。
    if (routeMeta(payload) === "consumed") {
      this.bodiesOf(tab).put(payload);
      return;
    }

    // 门控（单洞后缀不变量，纯按 seq）：
    // - virgin ＋ 批：一律收纳，当前 tab 也一样 —— 批收尾（`batchEnd`）· 取完（`catchUpTo`）· 切进来（`activate`）只建视口那一截
    //   （不是首条钉 floor、之后直渲：那样开页那一批的尾段会整段建成卡）；
    // - virgin ＋ 实时：新开 tab 直渲并钉 floor；
    // - seq ≥ floor：渲染；seq < floor：收纳（旧块 / 尾部优先回填 / 迟到块，与批哨兵无关）。
    // 账本里收着历史、还没建过卡的 tab 来了实时行：先物化一截尾段（takeTail 顺带钉 floor），再照常收这一行 ——
    //   直接按新行钉 floor 会把账本里整段历史钉死在下面。
    if (tab.window.floorSeq === null && !this.store.inBatch && tab.window.pendingCount > 0) {
      this.materializeTail(tab, TabStreamView.COLD_CHUNK);
    }
    const floor = tab.window.floorSeq;
    let render: boolean;
    if (floor === null) {
      render = !this.store.inBatch;
      if (render) tab.window.pinFloor(payload.seq);
    } else {
      render = tab.window.admit(payload.seq);
      // 〔骨架〕floor 之下、但已被物化过的那段（岛）里迟到的行 ⇒ 就地建卡，不收纳
      if (!render && tab.skeleton && !tab.skeleton.isPending(payload.seq)) render = true;
    }
    // 批期落在渲染窗口内中部的插入（seq ≥ floor 且 < 已渲染最高 seq：大增量批的老块）→ 缓冲，onBatchEnd 一次挂载（不逐帧往上方插，§21）。
    if (render && this.store.inBatch && payload.seq < tab.timeline.maxSeq) {
      tab.midBatchBuffer.push(payload);
      return;
    }
    if (!render) {
      tab.window.defer(payload);
      // 仪表(jsdom 单测无 main.ts,须防 undefined)
      if (window.__ccmPerf) window.__ccmPerf.recordsDeferred = (window.__ccmPerf.recordsDeferred ?? 0) + 1;
      return;
    }

    // 批期间走惰性高亮（代码块占位 ＋ IntersectionObserver 触发再补）
    const ctx = tabRenderContext(tab, this.host, this.store.inBatch);
    const beforeSize = tab.timeline.size;
    this.bodiesOf(tab).put(payload);
    renderContentRecord(payload, ctx, sink);
    const inserted = tab.timeline.size > beforeSize;
    if (inserted) tab.branchFolder.cardsAdded(); // 新卡可能落在回退掉的那一段里 ⇒ 帧末按清单重折
    if (inserted && payload.record.t === "reply" && payload.record.error) applyRetries(tab.streamEl, tab.retries); // 报错卡落下 ⇒ 照手上那一份重试串摆
  }

  /**
   * 一条新记录到了 —— 大纲与会话事实各记一笔「又长了」（O(1)，**不读记录**：判不判、算什么都在后端）。
   * - 大纲：本 tab 是 active、非批期、而且**还一次都没要过**（首个 tab 建出来时路径可能还没到）⇒ 要一次；
   * - 会话事实：非批期 ⇒ 要（不只 active：分叉 `↳` 在 tab 栏上、监控板每格都显示 context% 与 agent 数）；
   *   在途时再叫只并成一趟（`FactsSource.refresh`），带着上一份成品只读新写的那一截。批期不要 —— 批结束统一要（`batchEnd`）。
   */
  noteGrew(tab: Tab): void {
    tab.outline.markStale();
    tab.facts.markStale();
    if (!tab.outline.everFetched && !this.store.inBatch && this.store.activeId === tab.sessionId) {
      void tab.outline.refresh();
    }
    if (!this.store.inBatch) this.cold.grew(tab); // 没要过第一趟的后台 tab 只排着（`tab-cold-reads.ts`）
  }

  /** 这个 tab 的会话事实要再问一次（状态变了 · 那台说需手动变了 · ［重试］· 上限表换了）：第一趟还没轮到的后台 tab 只排着。 */
  wantFacts(tab: Tab): void {
    this.cold.want(tab);
  }

  /** 按 seq 去重（入口唯一一道）：见过 ⇒ `false`（不往下走）；没见过 ⇒ 记下（连同 monitor 连着跳过的那一段）、`true`。 */
  admit(tab: Tab, payload: JsonlLinePayload): boolean {
    if (tab.seenSeqs.has(payload.seq)) return false;
    if (payload.skipped_from !== undefined) tab.seenSeqs.addRange(payload.skipped_from, payload.seq);
    tab.seenSeqs.add(payload.seq);
    const at = this.tailAnchors.get(tab);
    if (payload.end !== undefined && (!at || payload.seq < at.seq)) this.tailAnchors.set(tab, { seq: payload.seq, end: payload.end });
    return true;
  }

  /**
   * 后端的一份会话事实落到 tab 上之后（`applyFacts`），消息流里跟着补画的那几样：收场通知照通知组摆（并组 · 交回过的收起 · 组头）·
   * 重试细条的结局 · 等批准那一轮的刻度 · 过程行的「现在：…」· 还没结果的那几步。
   */
  factsLanded(tab: Tab, f: SessionFacts, ch: FactsChange): void {
    this.notices.set(tab, f.notices);
    applyNotices(tab.streamEl, f.notices);
    applyRetries(tab.streamEl, tab.retries); // 按首条的 id
    if (ch.needs) tab.turnRail.render(); // 在等批准的那一轮琥珀
    // 过程行上的「现在：… / 等批准：…」跟着这台此刻的会话事实（后端在 `history-turns` 里拼）。
    if (ch.needs || ch.peek) void tab.turnFold.refresh();
    this.paintStepWaits(tab);
  }

  /**
   * 点进出在等（`waitCounts`）· 脸上在等的那一份换了（离开在等 · 又在等 · 直接换到另一轮在等都算）：
   * 等批准那一轮的刻度 · 画成在等的那几步重画（照 `needsOf` · `stepOf` 读：点不在等 ⇒ 不再说在等，事实说在等的那一步画成状态不明，
   * 事实要不到的时候也不卡着上一回那份；又在等 ⇒ 照手上的事实画回）。只动照事实画过的那几行（在等 · 状态不明）：
   * 还没画过的那几步画成什么只等事实说。
   */
  waitingMoved(tab: Tab): void {
    tab.turnRail.render();
    this.paintStepWaits(tab, '.step-line[data-call]:is([data-state="awaiting"], [data-state="unclear"])');
  }

  /**
   * 过程里还没结果的那几步照会话事实画：`pending[].state`（在跑 · 在等批准 · 状态不明）；事实里已经没有它（那一轮过去了、
   * 被截在上界外）⇒ 状态不明。结果已经到了的不动（`paintWaiting` 自己守）。
   */
  private paintStepWaits(tab: Tab, rows = '.step-line[data-call]:is([data-state="pending"], [data-state="running"], [data-state="awaiting"], [data-state="unclear"])'): void {
    const n = needsOf(tab);
    for (const row of tab.streamEl.querySelectorAll<HTMLElement>(rows)) {
      const call = row.dataset.call ?? "";
      const waited = n?.call === call ? waitedOf(tab, Date.now()) : null;
      paintWaiting(row, stepOf(tab, call), waited, n?.kind === "approve");
    }
  }

  /** 主线外清单到了（整份，带段）：折叠层按它重折。 */
  setBranch(tab: Tab, list: BranchList): void {
    tab.branchFolder.setList(list);
  }

  /** 这个 tab 的骨架账本（展开省掉的正文按它取偏移；没接上 ⇒ `null`）。 */
  ledgerOf(tab: Tab): SkeletonLedger | null {
    return tab.skeleton?.ledger ?? null;
  }

  /** 活卡挂在哪（消息流末尾那一格；没有这个 tab ⇒ `null`）。 */
  trailerOf(sid: string): HTMLElement | null {
    return this.store.tabs.get(sid)?.stream.trailerElement ?? null;
  }

  /** 这个 tab 的流容器（记录文件那一句 · 置顶提示挂在它里面）。 */
  streamElOf(tab: Tab): HTMLElement {
    return tab.streamEl;
  }

  /** 消息流内容那一层（换号条按发生那一刻追加在这里）。 */
  contentOf(tab: Tab): HTMLElement {
    return tab.stream.contentElement;
  }

  /** 贴着底没有（切走时记，切回来照它贴底）。 */
  stuckToBottom(tab: Tab): boolean {
    return tab.stream.stuckToBottom;
  }

  scrollToBottom(tab: Tab): void {
    tab.stream.scrollToBottom();
  }

  /** 从栏上摘下来（关掉待撤销）：流与查找面板都收起。 */
  hide(tab: Tab): void {
    tab.streamEl.classList.remove("active");
    tab.inputsEl.classList.remove("active");
  }

  /** `Ctrl+O` · 会话头开关：过程默认展开与否（每扇窗一份，所有 tab 一起换）。 */
  toggleProcessExpanded(): void {
    const on = !processExpandedDefault();
    setProcessExpandedDefault(on);
    // 当前 tab 当场排；后台的只记一笔（看不见的二十几个一起排，WebKitGTK 上这一下要好几秒）：空闲时一个一个排，切进来时还没排到就当场排（`showOnly`）。
    for (const t of this.store.tabs.values()) t.turnFold.setDefault(on, t.sessionId !== this.store.activeId);
    this.scheduleStaleFolds();
  }

  private staleFoldsScheduled = false;

  /** 后台 tab 还没按新默认排过的：空闲时排一个、再排自己，排完即停。 */
  private scheduleStaleFolds(): void {
    if (this.staleFoldsScheduled) return;
    const next = [...this.store.tabs.values()].find((t) => t.turnFold.isStale);
    if (!next) return;
    this.staleFoldsScheduled = true;
    const run = (): void => {
      this.staleFoldsScheduled = false;
      if (this.store.tabs.get(next.sessionId) === next) next.turnFold.flushStale();
      this.scheduleStaleFolds();
    };
    if (typeof window.requestIdleCallback === "function") {
      // 调度：自链 —— Ctrl+O 之后后台 tab 按新默认重排：空闲时排一个再排自己，都排过即停
      window.requestIdleCallback(run, { timeout: 2000 });
    } else {
      // 调度：自链 —— 上面那条在没有 rIC 时的兜底，同一条链
      window.setTimeout(run, 50);
    }
  }

  /** `Alt+↑` / `Alt+↓`：当前 tab 上 / 下一轮。 */
  stepTurn(dir: -1 | 1): void {
    const t = this.store.activeId !== null ? this.store.tabs.get(this.store.activeId) : undefined;
    t?.turnRail.step(dir);
  }

  /**
   * 「显示系统注入」：流根上一个类切显隐（不重渲染）；估高跟着换（关着 0、开着一条细条），骨架账本按新口径重排。
   * 切之前钉住视口里第一张看得见的卡，切完把它放回原来的屏幕位置（视口不跳）。
   */
  toggleInjected(): void {
    const on = !injectedShownDefault();
    setInjectedShownDefault(on);
    const t = this.store.activeId !== null ? this.store.tabs.get(this.store.activeId) : undefined;
    const pin = t ? firstVisibleCard(t.streamEl) : null;
    const before = pin?.getBoundingClientRect().top ?? 0;
    this.applyInjected(on);
    for (const tab of this.store.tabs.values()) {
      const w = tab.stream.contentElement.getBoundingClientRect().width;
      if (tab.skeleton && w > 0 && tab.skeleton.relayout(w, true)) this.settleLayoutLater(tab.skeleton);
    }
    if (t && pin?.isConnected) t.streamEl.scrollTop += pin.getBoundingClientRect().top - before;
  }

  /** 开关落到界面：流根的类 ＋ 估高口径。启动时也走一次。 */
  applyInjected(on: boolean): void {
    this.streamRootEl.classList.toggle("show-injected", on);
    setInjectedShown(on);
  }

  /** 会话头「⋯」里流的开关（接在这个标签页的右键菜单后面）。右侧灰字是那个动作此刻绑的键。 */
  streamToggles(): MenuItem[] {
    const chord = dispatcher.effectiveChord("session.toggle-process");
    return [
      { label: copyText("stream.injected.toggle"), checked: injectedShownDefault(), onClick: () => this.toggleInjected() },
      {
        label: copyText("stream.proc.toggle"),
        checked: processExpandedDefault(),
        detail: chord ? KeybindingDispatcher.prettyChord(chord) : undefined,
        onClick: () => this.toggleProcessExpanded(),
      },
    ];
  }

  /**
   * 大纲：向后端要新的一截（从上次的 `end` 接着要；在途就合并成一趟）。
   * 批期不要 —— 批结束时 active tab 统一要一次，后台 tab 切进来再要（`needsFetch`）。
   */
  private refreshOutline(tab: Tab): void {
    if (this.store.inBatch) return;
    void tab.outline.refresh();
  }

  /**
   * 够不够一屏：最后一张卡的 `getBoundingClientRect().bottom` 有没有够到滚动容器的下沿（真实布局，不吃估值）。
   * 不用「滚得动吗」（`scrollHeight − clientHeight > 1`）：没渲染过的卡贡献的是估值，估高了看起来滚得动、屏幕仍是半屏。
   * 没有布局时（jsdom，rect 恒为 0）退回算术判据 —— 不然补批整条路在测试里被静默关掉。
   * 「够到」把那张卡的下外边距与容器的下内边距算进去：贴底看时最后一张卡下面本来就留着这两截（真浏览器 28 ＋ 48px），
   * 不算的话贴底的 tab 永远「没满」，每切进来一次补一批。
   */
  private contentReachesBottom(tab: Tab): boolean {
    const el = tab.streamEl;
    const view = el.getBoundingClientRect();
    if (view.height <= 0) {
      // 拿不到真实布局（jsdom / 还没插进文档 / tab 不可见）⇒ 退回算术判据。
      return el.scrollHeight - el.clientHeight > 1;
    }
    const last = tab.stream.contentElement.lastElementChild;
    if (!last) return false; // 一张卡都没有 ⇒ 肯定没满
    // 1px 容差：HiDPI 分数像素下 rect 是小数，卡刚好贴到下沿时会差零点几像素。
    const gap = (parseFloat(getComputedStyle(last).marginBottom) || 0) + (parseFloat(getComputedStyle(el).paddingBottom) || 0);
    return last.getBoundingClientRect().bottom + gap >= view.bottom - 1;
  }

  /**
   * 补到 [`coldFilled`] 或账本弹尽：一截 {@link COLD_CHUNK} 条，一截可能只产出几张卡（工具结果注入进调用那一行、skip 记录占配额）。
   * 一次同步调用至多 {@link MATERIALIZE_ROUNDS_PER_CALL} 截（每一下有界）；没满、账本还有 ⇒ 下一帧接着补
   * （`scheduleFillContinuation`，与上翻补批同一条 rAF 自链）—— 不可滚的元素不产生 scroll，没有别的入口会再补。
   * 只建视口那一截：一截 150 条连建四截的话（600 行，一半落在折着的过程里 0 高），WebKit 冷切会停住那一帧一秒多。
   */
  private materializeUntilFilled(tab: Tab): void {
    if (tab.skeleton) {
      tab.skeleton.fillVisible(); // 〔骨架〕同上
      return;
    }
    for (let round = 0; round < TabStreamView.MATERIALIZE_ROUNDS_PER_CALL; round++) {
      if (tab.window.pendingCount === 0) return;
      if (round > 0 && this.coldFilled(tab)) return;
      this.materializeTail(tab, TabStreamView.COLD_CHUNK);
    }
    if (tab.window.pendingCount > 0 && !this.coldFilled(tab)) this.scheduleFillContinuation(tab);
  }

  /**
   * 冷开那一截够了没有：够到视口下沿（`contentReachesBottom`），而且贴底时离顶超过上翻补批的触发距离 ——
   * 不然贴底那一下的 scroll 落在触发区里，上翻补批接着一批 {@link FILL_BATCH} 条往上建（还没接骨架时走的是尾部窗口那一路）。
   */
  private coldFilled(tab: Tab): boolean {
    const el = tab.streamEl;
    return this.contentReachesBottom(tab) && el.scrollHeight - el.clientHeight > TabStreamView.TOP_TRIGGER_PX;
  }

  /**
   * 批量渲染内核（物化 / 上翻补批 / 缓冲 flush 共用）：
   * - sink 不接 onRealUserInput（历史 user 卡不触发自动切 tab）；branch / queue / title 为空操作（收纳时已喂过）；
   * - 不计未读（重放历史不是新消息；缓冲那份在缓冲时已计）；
   * - 惰性高亮 ＋ observe（滚入视口再高亮）；
   * - 插卡前 unwrapAll 摊平（邻居可能在 fold wrap 里）、批内暂停逐卡 snap（免得逐卡强制 reflow）、
   *   插完 reconcile 孤儿 tool_result（同步出账）、rebuildNow 无条件重折（flushPending 在主线没变时会跳过）。
   */
  private renderPayloadsBatch(tab: Tab, payloads: JsonlLinePayload[]): void {
    if (payloads.length === 0) return;
    const bodies = this.bodiesOf(tab);
    for (const p of payloads) bodies.put(p); // 交回占位 / 尾部窗口之后再建，正文从这里拿
    const ctx = tabRenderContext(tab, this.host, true);
    const sink: StreamSink = {
      timeline: tab.timeline,
      enhanceRoot: tab.streamEl, // IO 的 root = 本 tab 的滚动容器
      // 本机远端都挂（两条路都只要 sid）。
      onCardRendered: (el, rec) => {
        if (rec.t !== "said" && rec.t !== "reply") return;
        attachBranchButton(el, {
          uuid: rec.id,
          onFork: (uuid) => this.host.forkFrom(tab, uuid),
        });
      },
    };
    tab.branchFolder.unwrapAll();
    tab.stream.batchInsert(() => {
      for (const p of payloads) {
        try {
          renderContentRecord(p, ctx, sink);
        } catch (e) {
          console.error("[tabs] 批量渲染单条失败,跳过:", p.seq, e);
        }
      }
    });
    for (const el of reconcilePendingToolResults(ctx)) tab.timeline.removeByElement(el);
    tab.branchFolder.rebuildNow();
    applyNotices(tab.streamEl, this.notices.get(tab) ?? []); // 这一批里的通知卡照手上那一份通知组摆
    applyRetries(tab.streamEl, tab.retries); // 这一批里的细条 · 报错卡照手上那一份重试串摆（事实先到、卡后画）
  }

  /** 物化 tab 的尾段：从窗口账本弹出 seq 最高的 ≤ k 条建卡。对象是没有滚动位置要保的 tab，不做滚动补偿（那在 fillAbove）。 */
  private materializeTail(tab: Tab, k: number): void {
    this.renderPayloadsBatch(tab, tab.window.takeTail(k, TabStreamView.BATCH_BUDGET));
    this.updateSentinel(tab);
  }

  /**
   * 〔骨架〕向后端要这个会话的**骨架索引**，到了就接骨架。
   *
   * 只对**已经有渲染后缀**的 tab 要（`floor !== null`：骨架顶的是 `[0, floor)`）；
   * 每个 tab 只要一次（`skeletonFetch`）；瞬时失败 ⇒ 下一次触发点再问**一次**（有界、零定时器）。
   * 调用点只有两处：批结束时的 active tab、`switchTo` 切进来的那个 tab ⇒ 后台 tab 不花这一次。
   */
  private requestSkeleton(tab: Tab): void {
    if ((tab.skeletonFetch !== "idle" && tab.skeletonFetch !== "again") || !tab.parentPath) return;
    if (tab.window.floorSeq === null) return;
    const retry = tab.skeletonFetch === "again";
    // 瞬时失败的第一次 ⇒ `again`；结构性（老后端）或已经重问过 ⇒ `done`。
    const failed = (transient: boolean): void => {
      tab.skeletonFetch = transient && !retry ? "again" : "done";
      this.resumeTail(tab);
    };
    tab.skeletonFetch = "pending";
    const jsonlPath = tab.parentPath;
    const origin = tab.origin;
    const carried = this.carriedSkeletons.get(tab);
    if (carried) {
      this.carriedSkeletons.delete(tab);
      this.continueSkeleton(tab, carried.ledger, carried.end);
      return;
    }
    // 整份要到末尾（连冷开建的那一截尾巴）：尾巴的切点 · 折叠也得在账本里，收起时才交得回去（`release` 只认账本里的切点）。
    // 只要 `[0, floor)` 的话，冷开那一截与之后的实时行都在账本外，切走一条都不交。
    this.requestTailSkeleton(tab);
    const first = readSessionIndex(origin, jsonlPath, 0);
    // 〔欠账〕大纲**等这一趟**：索引顺带出清单（后端 `IndexRow::x`）⇒ 首屏同一份文件
    // 只读一遍；带不回（老后端 / 零条 / 失败）⇒ 它自己照旧从 0 要一份清单。
    tab.outline.awaitSeed(first.then(outlineSeedFromIndex));
    void first
      .then(async (res) => {
        if (this.store.tabs.get(tab.sessionId) !== tab) return; // 期间关掉了
        tab.skeletonFetch = "done";
        const got = ledgerFromIndex(res);
        if (!got.ok) {
          failed(res.failure !== "oldBackend");
          console.info(`[tabs] 骨架未接（${tab.sessionId.slice(0, 8)}）：${got.reason}`);
          return;
        }
        // 索引拉回来之前 tab 可能又长了：floor 之下还有索引没覆盖到的行 ⇒ **续传**（从上次的 end 接着要）；
        // 续不上 ⇒ 不接（盖不到尾段的账本接上去，占位里那一截没有行），同瞬时失败
        const floor = tab.window.floorSeq!; // 进来时判过不是 null，之后只会往下钉
        // 先接上了尾段那一截 ⇒ 整份要盖得住它的每一行，才换得上
        const partial = tab.skeleton && tab.skeleton.ledger.base > 0 ? tab.skeleton : null;
        let end = got.end;
        if (Math.max(floor, partial?.ledger.endSeq ?? 0) > got.ledger.endSeq) {
          const more = await readSessionIndex(origin, jsonlPath, got.end);
          if (!more.available) {
            failed(more.failure !== "oldBackend");
            return;
          }
          got.ledger.append(more.pages);
          end = more.end;
        }
        this.indexEnds.set(tab, end);
        if (this.store.tabs.get(tab.sessionId) !== tab) return;
        if (partial && tab.skeleton === partial) {
          this.rebaseSkeleton(tab, partial, got.ledger);
          return;
        }
        if (this.store.activeId !== tab.sessionId) {
          this.parkedSkeletons.set(tab, got.ledger); // 已经切走：停着，切回来再接
          return;
        }
        this.attachSkeleton(tab, got.ledger);
      })
      .catch((e: unknown) => {
        failed(true);
        console.warn(`[tabs] 骨架索引拉取失败（${tab.sessionId.slice(0, 8)}）：`, e);
      });
  }

  /**
   * 〔骨架〕**尾段那一截先要一份索引**：从这个 tab 见过的、带末字节的最老那一行之后要（后端只读那一截，不为它扫整份）。
   * 整份还没到时接上它（账本 `[那一行 + 1, 末尾)`，之上那一截算在占位里、不画），补可见区照旧扣掉折着的过程；
   * 整份到了换上整份（`rebaseSkeleton`）。整份先到 · 切走了 · 期间关掉了 ⇒ 这一份不用；要不到 ⇒ 等整份。
   */
  private requestTailSkeleton(tab: Tab): void {
    const at = this.tailAnchors.get(tab);
    const floor = tab.window.floorSeq;
    if (!at || floor === null || at.seq + 1 >= floor || tab.skeleton || !tab.parentPath) return;
    void readSessionIndex(tab.origin, tab.parentPath, at.end)
      .then((res) => {
        if (tab.skeleton || tab.skeletonFetch !== "pending" || !this.inFront(tab)) return;
        const got = ledgerFromIndex(res, at.seq + 1);
        if (!got.ok || tab.window.floorSeq! > got.ledger.endSeq) return;
        this.attachSkeleton(tab, got.ledger);
      })
      .catch((e: unknown) => console.warn(`[tabs] 尾段索引拉取失败（${tab.sessionId.slice(0, 8)}）：`, e));
  }

  /** 〔骨架〕整份索引到了、骨架先接的是尾段那一截：同一个骨架换上整份账本（折叠先交给新账本），列宽跟上，还在眼前就补一次可见区。 */
  private rebaseSkeleton(tab: Tab, view: SkeletonView, ledger: SkeletonLedger): void {
    tab.turnFold.seedFolds(ledger);
    view.rebase(ledger);
    this.relayoutOnColumnChange(tab);
    if (this.inFront(tab)) this.fillSkeleton(tab);
  }

  /**
   * 〔骨架〕从上一代接过来的账本：盖不到新尾段 ⇒ 从它的末字节续到末尾，续上了照常接；盖得到 ⇒ 一问不发、直接接
   * （尾段之后的那几行接上之后由 `extendIndex` 续）。续不上（要不到）⇒ 这一份不用了，下一次触发点从 0 要（同瞬时失败）。
   */
  private continueSkeleton(tab: Tab, ledger: SkeletonLedger, end: number): void {
    const short = tab.window.floorSeq! > ledger.endSeq; // 进来时判过 floor 不是 null
    const more = short ? readSessionIndex(tab.origin, tab.parentPath!, end) : Promise.resolve(null);
    void more
      .then((res) => {
        if (this.store.tabs.get(tab.sessionId) !== tab) return;
        if (res && !res.available) {
          tab.skeletonFetch = "again";
          this.resumeTail(tab);
          return;
        }
        if (res) ledger.append(res.pages);
        this.indexEnds.set(tab, res ? res.end : end);
        tab.skeletonFetch = "done";
        if (this.store.activeId !== tab.sessionId) {
          this.parkedSkeletons.set(tab, ledger);
          return;
        }
        this.attachSkeleton(tab, ledger);
      })
      .catch((e: unknown) => {
        tab.skeletonFetch = "again";
        this.resumeTail(tab);
        console.warn(`[tabs] 骨架续传失败（${tab.sessionId.slice(0, 8)}）：`, e);
      });
  }

  /**
   * 〔骨架〕接上了的账本续到记录文件末尾（从上次索引的末字节要，只读新写的那一截）：已建的卡比账本长（实时行）才续。
   * 续上的行进了账本，`release` 才认得它们的切点 · 折叠。同一个 tab 同时只续一趟；续不上就算了，下一次再续。
   */
  private extendIndex(tab: Tab): void {
    const sk = tab.skeleton;
    const end = this.indexEnds.get(tab);
    if (!sk || end === undefined || !tab.parentPath || this.extending.has(tab)) return;
    if (tab.timeline.maxSeq < sk.ledger.endSeq) return;
    this.extending.add(tab);
    void readSessionIndex(tab.origin, tab.parentPath, end)
      .then((res) => {
        if (!res.available || this.store.tabs.get(tab.sessionId) !== tab || tab.skeleton !== sk) return;
        sk.ledger.append(res.pages);
        this.indexEnds.set(tab, res.end);
      })
      .catch((e: unknown) => console.warn(`[tabs] 骨架续到末尾失败（${tab.sessionId.slice(0, 8)}）：`, e))
      .finally(() => this.extending.delete(tab));
  }

  /**
   * 接骨架：`[0, floor)` 画成占位。**接之前先对拍 seq 空间** —— 抽几条还在 pending 的记录，
   * 索引里同一个 seq 那一行的记录类必须与它一样（两边都是后端给的类）；对不上（本地截断重读换过 seq，INVARIANTS §25）
   * 就**不接**，退回尾部窗口（不许硬对）。
   */
  private attachSkeleton(tab: Tab, ledger: SkeletonLedger): void {
    const floor = tab.window.floorSeq;
    if (floor === null || tab.skeleton) return;
    for (const p of tab.window.peek(8, ledger.base)) {
      const at = ledger.factsOf(p.seq)?.t;
      if (at !== p.record.t) {
        console.warn(
          `[tabs] 骨架未接（${tab.sessionId.slice(0, 8)}）：seq ${p.seq} 是 ${p.record.t}，在索引里是 ${String(at)} —— seq 空间对不上`,
        );
        this.resumeTail(tab);
        return;
      }
    }
    const view: SkeletonView = new SkeletonView(ledger, tab.streamEl, tab.timeline, {
      // 正文先从尾部窗口拿、再从缓存拿（缓存里的都见过：只建卡），剩下的才按偏移取
      materialize: (lo, hi) => {
        const cached = this.bodiesOf(tab).takeRange(lo, hi).filter((p) => routeMeta(p) === "content");
        const taken = [...tab.window.takeRange(lo, hi), ...cached].sort((a, b) => a.seq - b.seq);
        this.renderPayloadsBatch(tab, taken);
        return this.fetchMissingRows(tab, view, lo, hi, new Set(taken.map((p) => p.seq)));
      },
      prefetch: (lo, hi) => this.prefetchRows(tab, view, lo, hi),
      // 交回的行早到过（`seenSeqs`）⇒ 滚回来按偏移取回、只建卡（`fetchMissingRows` 的「见过的」那一支）
      released: (_ranges, cards) => {
        forgetDetached(tab, tab.streamEl, cards);
        tab.branchFolder.rebuildNow();
      },
    });
    // 折叠先交给账本：占位插进去就是折后的高、补可见区不建折着的过程行（不先交 ⇒ 插完排版时再改高、再钉视口，这一帧多排两次版）
    tab.turnFold.seedFolds(ledger);
    // 在视口上方插一块高占位：同 `fillAbove` 的纪律 —— 关原生锚定、同一个同步任务里按 ΔscrollHeight 补偿
    const el = tab.streamEl;
    const beforeH = el.scrollHeight;
    const beforeTop = el.scrollTop;
    try {
      el.style.overflowAnchor = "none";
      view.attach(floor);
      el.scrollTop = beforeTop + (el.scrollHeight - beforeH);
    } finally {
      el.style.overflowAnchor = "";
    }
    tab.skeleton = view;
    this.updateSentinel(tab);
    if (this.store.activeId === tab.sessionId) {
      view.fillVisible();
      this.refineNearby(tab); // 第二级
    }
    // 骨架接上 ⇒ 正文不必再驻留：丢掉的那些滚到时按偏移要回来。
    // 前端账本只留离已渲染尾巴最近的一批（第一次上翻不用等 IPC）。
    // monitor 的重放缓冲那一半不用再登记了：它对**每个**会话都只留尾巴（`event_replay·rs` 头注「容量」）。
    tab.window.keepHighest(TabStreamView.FILL_BATCH);
  }

  /**
   * 〔骨架〕**按偏移取正文**：物化 `[lo, hi)` 时，账本里没有、也还没到过的那些
   * 会建卡的行（`seenSeqs` 里没有、索引说它不是「不建卡」的那种）⇒ 按索引里的字节边界向后端要
   * （`record-reads.ts::readRange` = 那台后端 `history-page` 带 `until`），回来的行**走 `onLine` 全套**
   * （去重、旁路记账、门控 —— 这段已经不在占位里了，门控会就地建卡），与重放来的行一视同仁。
   *
   * 今天它补的是「重放还没推到」的那一截（远端尾部优先快照的回填期、大会话启动重放的在途期）；
   * 它也是「骨架不带正文」那条路的另一半 —— 等 `EventReplay.history` 加上界，
   * 没推过来的历史就全靠它取。连续缺的行并成一段、一段一次 IPC；同一段不会被要两次
   * （骨架把它标成已物化之后就不会再交给宿主）。
   */
  private fetchMissingRows(
    tab: Tab,
    view: SkeletonView,
    lo: number,
    hi: number,
    taken: ReadonlySet<number>,
  ): Array<[number, number]> {
    if (!tab.parentPath) return [];
    const ledger = view.ledger;
    // 「缺」= 会建卡、而这一次没从账本里取到 —— 两种来历：重放没推过来（没见过），
    // 或见过、但骨架接上之后被丢出账本（`keepHighest`）。两种回来之后喂法不同，见下。
    // 不建卡的行在这里也算「有」（切段）：一段里只装要的行，回来的不必再筛（标题那几类不许从历史里喂进 `onLine`）。
    const runs = rowRuns(ledger, lo, hi, (s) => taken.has(s) || ledger.factsOf(s)!.dr === undefined);
    const origin = tab.origin;
    let inflight = this.rangeFetches.get(tab);
    if (!inflight && runs.length > 0) {
      inflight = new Set();
      this.rangeFetches.set(tab, inflight);
    }
    for (const { a, b, offset, until } of runs) {
      const fetched: Promise<void> = readRange(origin, tab.parentPath, offset, until, a)
        .then((payloads) => {
          if (this.store.tabs.get(tab.sessionId) !== tab) return;
          // 没见过的 ⇒ 走 `onLine` 全套（旁路记账、去重、门控）；
          // 见过的 ⇒ 旁路账早记过了、去重会把它拒掉 ⇒ 只建卡（meta 那几类照旧不建）。
          const fresh = payloads.filter((p) => !tab.seenSeqs.has(p.seq));
          const again = payloads.filter(
            (p) => tab.seenSeqs.has(p.seq) && routeMeta(p) === "content",
          );
          // 取回中的那块占位与卡同一个任务里换（骨架那一侧钉视口）
          view.landed(a, b, () => {
            this.feedHistoryRows(tab, fresh);
            tab.seenSeqs.addRange(a, b); // 这一段整段到过（不可显示的也算）
            if (again.length > 0) this.renderPayloadsBatch(tab, again);
          });
          // 真高换了估高，视口里可能又露出占位（没有 scroll 事件来叫）⇒ 还在眼前就再补一次
          if (this.inFront(tab) && tab.skeleton === view) this.fillSkeleton(tab);
        })
        .catch((e: unknown) => {
          if (this.store.tabs.get(tab.sessionId) === tab) view.failed(a, b);
          console.warn(`[tabs] 按偏移取正文失败 [${a},${b})：`, e);
          throw e instanceof Error ? e : new Error(String(e)); // 「跳」要说得出没取到的原因
        });
      // 记进在途集合（「跳」等它落完），落完自己出列；没人等它时失败也不算没接住
      const set = inflight!;
      set.add(fetched);
      fetched.catch(() => {});
      void fetched.finally(() => set.delete(fetched)).catch(() => {});
    }
    return runs.map(({ a, b }) => [a, b]);
  }

  private bodiesOf(tab: Tab): BodyCache {
    let c = this.bodies.get(tab);
    if (!c) this.bodies.set(tab, (c = new BodyCache()));
    return c;
  }

  /**
   * 〔骨架〕**预取**（`SkeletonHost.prefetch`）：视口远处还是占位的 `[lo, hi)` 里，正文不在手上（尾部窗口 · 缓存都没有）、
   * 也不在途的会建卡的行，照 `fetchMissingRows` 的切段按偏移取回 —— 不建卡。回来的：见过的进缓存；
   * 没见过的、还在占位里的走 `onLine` 全套（旁路记账、去重），门控把它收进尾部窗口（同重放推来的历史）。取不到不出声（翻到那里照旧取）。
   */
  private prefetchRows(tab: Tab, view: SkeletonView, lo: number, hi: number): void {
    if (!tab.parentPath) return;
    const bodies = this.bodiesOf(tab);
    let busy = this.prefetching.get(tab);
    if (!busy) this.prefetching.set(tab, (busy = []));
    const inFlight = busy;
    const ledger = view.ledger;
    const have = (s: number): boolean =>
      ledger.factsOf(s)!.dr === undefined ||
      !view.isPending(s) ||
      bodies.has(s) ||
      tab.window.has(s) ||
      inFlight.some(([a, b]) => s >= a && s < b);
    for (const { a, b, offset, until } of rowRuns(ledger, lo, hi, have)) {
      const run = [a, b] as const;
      inFlight.push(run);
      void readRange(tab.origin, tab.parentPath, offset, until, a)
        .then((payloads) => {
          if (this.store.tabs.get(tab.sessionId) !== tab || tab.skeleton !== view) return;
          const floor = tab.window.floorSeq;
          const fresh: JsonlLinePayload[] = [];
          for (const p of payloads) {
            if (tab.seenSeqs.has(p.seq)) bodies.put(p);
            else if (floor !== null && p.seq < floor && view.isPending(p.seq)) fresh.push(p);
          }
          this.feedHistoryRows(tab, fresh);
        })
        .catch((e: unknown) => console.info(`[tabs] 预取正文没取到 [${a},${b})：`, e))
        .finally(() => {
          const i = inFlight.indexOf(run);
          if (i >= 0) inFlight.splice(i, 1);
        });
    }
  }

  /**
   * 按偏移取回的**历史**行喂进 `onLine` —— 必须按**重放**的语义喂，不能按 live：
   * live 语义下历史 user 卡会触发 `userActive`（自动切 tab / 拉前 monitor）。
   * ⇒ 对这一个 tab 走一遍批：`inBatch` 置位（`userActive` 认它）；
   * 喂完把批期缓冲的中部插入一次挂载、按已有的主线外清单重折（增量读不知道之后的回退，清单由实时帧给）；
   * 再记一笔「又长了」（批期里每行那一笔都没去要）：过程的划段 · 会话事实按补上的这段重要 —— 不然新补的卡按补之前那一份
   * 归进还开着的那一段过程（在等批准 / 在跑的那一轮的尾巴），折着看不见。
   * 若此刻本来就在一个真批里（启动重放未完），只喂不收 —— 真批的 `onBatchEnd` 会收。
   */
  private feedHistoryRows(tab: Tab, payloads: JsonlLinePayload[]): void {
    if (payloads.length === 0) return;
    noteHistoryArrived();
    const wasBatch = this.store.inBatch;
    this.store.inBatch = true;
    try {
      for (const p of payloads) this.host.onLine(p);
    } finally {
      noteHistoryFed(payloads.length);
      this.store.inBatch = wasBatch;
      if (!wasBatch) {
        this.flushMidBatchBuffer(tab);
        tab.branchFolder.rebuildNow();
        this.noteGrew(tab);
      }
    }
  }

  /**
   * **按行号往下取一批**：账本空了、渲染窗口最老那一条
   * 不是第 0 行 ⇒ 问 `[floor − FILL_BATCH, floor)`（`record-reads.ts::readLines`，后端 `history-lines`）。
   *
   * 这是没接骨架的 tab 的取回路（接了骨架的按字节取，`fetchMissingRows`）。monitor 的重放缓冲每个会话
   * 只留尾巴（`event_replay·rs::REPLAY_TAIL_KEEP`），F5 之后更早的从这里要回来；没被修剪过的会话问一次就到顶。
   *
   * 回来的行：没见过的 ⇒ `feedHistoryRows`（批语义 ＋ 不复活远端 tab，落进账本）；见过而被修剪出账本的 ⇒
   * 直接放回账本（`restore`，旁路账早记过了）。然后照旧从账本补到屏上（`fillAbove`）。
   * 一个 tab 同时只问一批（`fetching`）；失败 ⇒ 下一次上翻再问一次，连续第二次才停（`BelowState` 头注）。
   */
  private fetchBelow(tab: Tab): void {
    const range = tab.window.belowRange(TabStreamView.FILL_BATCH);
    if (!range || !tab.parentPath) return;
    tab.window.markFetchingBelow(range.until);
    this.updateSentinel(tab);
    void readLines(tab.origin, tab.parentPath, range.from, range.until, TabStreamView.BELOW_BUDGET_MS)
      .then((page) => {
        if (this.store.tabs.get(tab.sessionId) !== tab) return; // 期间关掉了
        const fresh = page.payloads.filter((p) => !tab.seenSeqs.has(p.seq));
        for (const p of page.payloads) {
          if (tab.seenSeqs.has(p.seq) && routeMeta(p) === "content") {
            tab.window.restore(p);
          }
        }
        this.feedHistoryRows(tab, fresh);
        tab.seenSeqs.addRange(page.from, page.next); // 同上
        tab.window.markFetchedBelow(range.from);
        this.updateSentinel(tab);
        if (this.inFront(tab) && tab.streamEl.scrollTop <= TabStreamView.TOP_TRIGGER_PX) {
          this.fillAbove(tab);
        }
      })
      .catch((e: unknown) => {
        if (this.store.tabs.get(tab.sessionId) !== tab) return;
        tab.window.markBelowFailed(e instanceof Error ? e.message : String(e));
        this.updateSentinel(tab);
        console.warn(`[tabs] 按行号取更早的消息失败 [${range.from},${range.until})：`, e);
      });
  }

  /** 每个 tab 在途的「往后补」（`recoverFromGap`）—— 同一个 tab 同时只补一趟。 */
  private readonly forwardFills = new WeakSet<Tab>();

  /**
   * **会话流丢过格之后补这一个 tab**（`TabManager.onStreamGap`）：
   *
   * ① 账本（还没上屏的）整份出账（`dropPending`）—— 之后往上翻按行号取回（`fetchBelow`）；
   * ② 从「见过的最大行号 + 1」起按行号往后取到末尾（`readLines` 不给 `until`，一段 ≤ 1 MiB，取到 `eof`）——
   *    丢在已上屏那一段之后的新行从这里回来；多取的（其实到过的）由 `(sid, seq)` 去重吃掉。
   * 取回来的走 `feedHistoryRows`（批语义、不复活远端 tab）。一行都没见过的 tab 不往后取（那会把整份会话拉一遍；
   * 它的内容等下一次宣告 / 下一行，或往上翻按行号取）。
   *
   * 往后补是**一件事**：开头造一次期限（{@link TabStreamView.GAP_FILL_BUDGET_MS}），每一问交剩下的；
   * 到点了还没到末尾 ⇒ 停、记一行（这个 tab 缺的那一截等下一次宣告 / 往上翻再要）。
   */
  recoverFromGap(tab: Tab): void {
    tab.window.dropPending();
    this.updateSentinel(tab);
    if (!tab.parentPath || tab.seenSeqs.isEmpty || this.forwardFills.has(tab)) return;
    this.forwardFills.add(tab);
    this.readForward(tab, tab.parentPath, tab.seenSeqs.max + 1, undefined, () => this.forwardFills.delete(tab));
  }

  /**
   * 上流点之下缺得比这还多 ⇒ 不往后接那一整段，tab 整份重来、只取上流点之下这么多行（与壳留存每会话留的尾巴
   * `event_replay.rs::REPLAY_TAIL_KEEP` 同值：重来之后手上的就是 F5 之后重放会推来的那一截），更早的往上翻时按行号 / 按骨架取回。
   */
  private static readonly WATCH_REFILL_MAX = 600;

  /**
   * **这个会话刚进了这条流的「在看」名单**（`TabManager.onSessionWatch`）：这份记录从第 `seq` 行起上流，
   * 之前没在看的那段没上流 ⇒ 补上 `[已有, seq)`，之后的由流接着交（重叠处按 `(sid, seq)` 去重）：
   *
   * - 缺口不大（≤ {@link TabStreamView.WATCH_REFILL_MAX}）⇒ 从见过的、`seq` 之下最大的那一行之后按行号取到 `seq`；
   * - 缺得多（没在看了很久）⇒ tab 整份重来（`restartContent`），只取 `seq` 之下那一截尾巴、一直取到末尾
   *   （重来时丢掉的、已经到过的实时行也在里面）；取完它还在眼前 ⇒ 照切进来那样物化、接骨架（`activate`）；
   * - `seq` 之下一行都没见过 ⇒ 同上，只是不用重来。
   * 同一个会话的另一份记录（路径对不上）不归这个 tab。
   */
  catchUpTo(tab: Tab, path: string, seq: number): void {
    if (tab.parentPath && tab.parentPath !== path) return;
    const have = tab.seenSeqs.maxBelow(seq);
    if (have + 1 >= seq) return;
    if (have >= 0 && seq - (have + 1) <= TabStreamView.WATCH_REFILL_MAX) {
      this.readForward(tab, path, have + 1, seq);
      return;
    }
    // 分两截取：先取上流点之下视口那一截（取到末尾），取完它还在眼前就照切进来那样物化视口那一截、停下来看时接骨架；
    // 再取更早的那一截，落在已建那一截之下、只进账本（往上翻时从账本补）。一次取整截的话点开新 tab 要空白着等完几页、喂完几百行。
    // 取回来的按批语义进账本、不建卡（当前的那一个也不建：批里来的一律收纳）。
    // 冷起首个标签页的正文走的就是这一趟（壳冷起不整份重放）⇒ 启动管线那份 timeline 在视口那一截落地时落盘（只第一次，`startup-perf.ts`）。
    const from = Math.max(0, seq - TabStreamView.WATCH_REFILL_MAX);
    const first = Math.max(from, seq - TabStreamView.WATCH_FIRST_ROWS);
    const landed = (fresh: Tab): void => {
      if (this.inFront(fresh)) this.activate(fresh);
      noteColdFilled();
      if (first > from) this.readForward(fresh, path, from, first, () => this.updateSentinel(fresh));
    };
    if (have < 0) {
      this.readForward(tab, path, first, undefined, () => landed(tab));
      return;
    }
    // 正文要整份重来：视口那一截先取回来、旧的那一份照摆着；取回来之后同一个任务里拆旧换新、喂进去、物化（不留空帧）。
    void this.collectForward(tab, path, first).then((pages) => {
      if (pages === null || this.store.tabs.get(tab.sessionId) !== tab) return;
      const fresh = this.restartTail(tab);
      for (const page of pages) {
        this.feedHistoryRows(fresh, page.payloads.filter((p) => !fresh.seenSeqs.has(p.seq)));
        fresh.seenSeqs.addRange(page.from, page.next);
      }
      landed(fresh);
    });
  }

  /**
   * 按行号从 `from` 取到末尾、先攒着不喂（{@link TabStreamView.catchUpTo} 整份重来那一形：取回来之前旧的那一份照摆着）。
   * 同 {@link TabStreamView.readForward} 一件事一个期限；到点 · 取失败 · 这个 tab 已经换了 ⇒ `null`（旧的那一份照留）。
   */
  private async collectForward(tab: Tab, path: string, from: number): Promise<Awaited<ReturnType<typeof readLines>>[] | null> {
    const budget = budgetWithin(TabStreamView.GAP_FILL_BUDGET_MS);
    const pages: Awaited<ReturnType<typeof readLines>>[] = [];
    let at = from;
    for (;;) {
      const leftMs = remaining(budget);
      if (leftMs <= 0) {
        console.warn(`[tabs] 整份重来前取尾段没在期限内取完（${tab.sessionId.slice(0, 8)}，停在第 ${at} 行）`);
        return null;
      }
      let page: Awaited<ReturnType<typeof readLines>>;
      try {
        page = await readLines(tab.origin, path, at, undefined, leftMs);
      } catch (e) {
        console.warn(`[tabs] 整份重来前取尾段失败（${tab.sessionId.slice(0, 8)}，从第 ${at} 行）：`, e);
        return null;
      }
      if (this.store.tabs.get(tab.sessionId) !== tab) return null;
      pages.push(page);
      if (page.eof || page.next <= at) return pages;
      at = page.next;
    }
  }

  /** 冷起补尾段先取的那一截：上流点之下这么多行（一屏多一点：冷开物化一次至多建 `COLD_CHUNK × MATERIALIZE_ROUNDS_PER_CALL` 行）。 */
  private static readonly WATCH_FIRST_ROWS = 160;

  /**
   * **按行号往后读一段**（`[from, until)`，`until` 缺 ＝ 到末尾）喂进这个 tab：一段 ≤ 1 MiB，接着取到头；
   * 取回的走 `feedHistoryRows`（批语义、不复活远端 tab），见过的由 `(sid, seq)` 去重吃掉。
   * 是**一件事**：开头造一次期限（{@link TabStreamView.GAP_FILL_BUDGET_MS}），每一问交剩下的；到点了还没取完 ⇒ 停、记一行。
   * 补进来的行按批语义喂、不出「真用户输入上屏」⇒ 补完、真喂进了行、这个 tab 在眼前 ⇒ 大纲接着要一截（补进来的可能有人说的）。
   */
  private readForward(tab: Tab, path: string, from: number, until: number | undefined, finish: () => void = () => {}): void {
    const budget = budgetWithin(TabStreamView.GAP_FILL_BUDGET_MS);
    let fed = false;
    const done = (): void => {
      if (fed && this.store.activeId === tab.sessionId && this.store.tabs.get(tab.sessionId) === tab) this.refreshOutline(tab);
      finish();
    };
    const step = (at: number): void => {
      const leftMs = remaining(budget);
      if (leftMs <= 0) {
        done();
        console.warn(`[tabs] 按行号往后补没在期限内补完（${tab.sessionId.slice(0, 8)}，停在第 ${at} 行）`);
        return;
      }
      void readLines(tab.origin, path, at, until, leftMs)
        .then((page) => {
          if (this.store.tabs.get(tab.sessionId) !== tab) return done();
          const fresh = page.payloads.filter((p) => !tab.seenSeqs.has(p.seq));
          if (fresh.length > 0) fed = true;
          this.feedHistoryRows(tab, fresh);
          tab.seenSeqs.addRange(page.from, page.next); // 同上
          if (page.eof || page.next <= at || (until !== undefined && page.next >= until)) return done();
          step(page.next);
        })
        .catch((e: unknown) => {
          done();
          console.warn(`[tabs] 按行号往后补失败（${tab.sessionId.slice(0, 8)}，从第 ${at} 行）：`, e);
        });
    };
    step(from);
  }

  /**
   * 批期缓冲的「窗口内中部插入」（大增量批的老块）一次挂载：排序后走渲染内核（含 unwrapAll / rebuildNow ——
   * 随后的 flushPending 在主线没变时会跳过重折）。在 onBatchEnd 的 flushPending / reconcile 之前调。
   */
  private flushMidBatchBuffer(tab: Tab): void {
    if (tab.midBatchBuffer.length === 0) return;
    const payloads = tab.midBatchBuffer.sort((a, b) => a.seq - b.seq);
    tab.midBatchBuffer = [];
    // 已知取舍(D 审计):批末 flush 不做选区守卫——unwrap/rebuild 会杀进行中选区,
    // 但 flush 不可延迟(数据必须落),且触发面(选中文本时恰逢远端大增量批)极窄。
    this.renderPayloadsBatch(tab, payloads);
  }

  /**
   * 上翻补批。守卫：防重入 / 账空 / 选区进行中（unwrap / rebuild 会杀掉进行中的选区，等下次 scroll 再试）。
   * 补偿：临时关原生锚定（免得与手动补偿叠加），测量 → 渲染 → scrollTop 回写在同一个同步任务里（不许 await / rAF 打断）。
   * rAF 自链：零高批 / 不足一屏时没有 scroll 事件，补完复检直到离开触发区或账尽。
   */
  /** 〔骨架〕这个 tab 的骨架还会来：有记录路径、索引还没要或在途，或者要到了停着等切回来接（停着的 · 从上一代接过来的）。 */
  private awaitingSkeleton(tab: Tab): boolean {
    if (!tab.parentPath) return false;
    return tab.skeletonFetch === "idle" || tab.skeletonFetch === "pending" || this.parkedSkeletons.has(tab) || this.carriedSkeletons.has(tab);
  }

  /**
   * 〔骨架〕骨架来不了（要不到索引 · seq 空间对不上）：等骨架时停着的那一路（轮次已落地 ⇒ `fillAbove` 不补）可能拦下过补批，
   * 还在眼前就接着走尾部窗口那一路补。轮次没落地 ⇒ 什么都没拦过，照旧等下一次滚动。
   */
  private resumeTail(tab: Tab): void {
    if (tab.turnFold.all.length > 0 && this.inFront(tab)) this.fillAbove(tab);
  }

  /**
   * 〔建过的卡有上限〕没接骨架的 tab 建过的卡超过 [`BUILT_CARDS_CAP`] ⇒ 视口上方 `KEEP_SCREENS` 屏之外的那一截交回尾部窗口：
   * 摘卡（视口钉住第一张看得见的卡）、低水位抬到切点、那一截的正文从缓存放回账本（往上翻照补批补回来）。
   * 只在轮与回答的开头切（同骨架的 `release`）；那一截见过的行要整段都在缓存里，缺一行就切在它之前。
   * 视口下方的不交（尾部窗口只认后缀）；视口拿不到布局 ⇒ 不动。
   */
  private capBuilt(tab: Tab): void {
    const floor = tab.window.floorSeq;
    if (tab.skeleton || floor === null || tab.timeline.size <= this.builtCap) return;
    const el = tab.streamEl;
    const view = el.getBoundingClientRect();
    if (view.height <= 0) return;
    const limit = view.top - view.height * SkeletonView.KEEP_SCREENS;
    const bodies = this.bodiesOf(tab);
    let cut = floor;
    let s = floor;
    for (const e of tab.timeline.between(floor, tab.timeline.maxSeq + 1)) {
      const r = e.element.getBoundingClientRect();
      if (r.width === 0 && r.height === 0) continue; // 藏着的
      if (r.top > limit) break;
      let whole = true;
      for (; s < e.seq; s++) if (tab.seenSeqs.has(s) && !bodies.has(s)) whole = false;
      if (!whole) break;
      const rec = bodies.get(e.seq)?.record;
      if (e.kind === "card" && rec && rec.draw === "card" && (rec.t === "reply" || rec.human)) cut = e.seq;
    }
    if (cut <= floor) return;
    const anchor = firstVisibleCard(el);
    const anchorTop = anchor?.getBoundingClientRect().top ?? 0;
    const cards: HTMLElement[] = [];
    try {
      el.style.overflowAnchor = "none";
      for (const e of tab.timeline.removeBetween(floor, cut)) {
        cards.push(e.element);
        e.element.remove();
      }
      forgetDetached(tab, el, cards);
      tab.branchFolder.rebuildNow();
      tab.window.raiseFloor(cut);
      for (const p of bodies.takeRange(floor, cut)) if (routeMeta(p) === "content") tab.window.restore(p);
      this.updateSentinel(tab); // 哨兵（「还有 N 条」）在顶上：一并算进补偿
      if (anchor?.isConnected) {
        const delta = anchor.getBoundingClientRect().top - anchorTop;
        if (delta !== 0) el.scrollTop += delta;
      }
    } finally {
      el.style.overflowAnchor = "";
    }
  }

  private fillAbove(tab: Tab): void {
    // 骨架接上了 ⇒ 不从尾巴往上一批批补，只物化与视口相交的那段占位
    if (tab.skeleton) {
      tab.skeleton.fillVisible();
      return;
    }
    // 轮次已经落地、骨架还会来 ⇒ 尾部窗口不往上补：它扣不掉折着的过程，过程卡建出来就藏成 0 高、屏总不满，一批批建下去全是看不见的卡
    // （冷切一条长会话照样建满 600 行）。接上之后照账本补可见区；要不到索引再接着走这一路（`resumeTail`）。
    // 轮次还没到 ⇒ 照旧补（建出来的过程卡露着、占高，屏一满就停）。
    if (tab.turnFold.all.length > 0 && this.awaitingSkeleton(tab)) return;
    if (this.renderingFill) return;
    if (tab.window.pendingCount === 0) {
      // 账本空了、渲染窗口最老那一条不是第 0 行 ⇒ 按行号往下问一批（`fetchBelow`）。
      if (tab.window.wantsBelow) this.fetchBelow(tab);
      return;
    }
    const sel = document.getSelection();
    if (sel && !sel.isCollapsed) return;
    const el = tab.streamEl;
    this.renderingFill = true;
    try {
      el.style.overflowAnchor = "none";
      const beforeH = el.scrollHeight;
      const beforeTop = el.scrollTop;
      this.renderPayloadsBatch(tab, tab.window.takeTail(TabStreamView.FILL_BATCH, TabStreamView.BATCH_BUDGET));
      // 哨兵刷新必须在补偿回写**之前**:账尽移除的 ±30px 计入 Δ 一并吃掉——
      // 移除若在补偿后,dev(无锚定)会在"会话第一条"处一次性跳 30px(D 审计)。
      this.updateSentinel(tab);
      el.scrollTop = beforeTop + (el.scrollHeight - beforeH);
    } finally {
      // 还原必须在 finally:渲染内核抛出时留下 overflow-anchor:none = 该 tab 永久
      // 失去原生锚定,违反 §21.2 且无自愈(D 审计,两家共识)
      el.style.overflowAnchor = "";
      this.renderingFill = false;
    }
    this.scheduleFillContinuation(tab);
  }

  /**
   * 上翻补批 / 补满一屏的**下一帧复检**（rAF 自链的那一跳）：补完一批下一帧再看一眼，仍在触发区 / 仍不可滚 /
   * 仍没满一屏且账本有余就再补一批（`fillAbove`）；切走了（`activeId` 守卫）或账尽即停。
   * 从 `fillAbove` 末尾抽出来，`materializeUntilFilled` 一次调用补不满时也从这里接着补；
   * 「仍没满一屏」那一问用真实布局（`contentReachesBottom`），不只看滚不滚得动。
   */
  private scheduleFillContinuation(tab: Tab): void {
    // 调度：自链 —— 向上补料批末复检：仍在触发区且账本有余就再补，切走了 · 关掉了 · 主人拆掉了或账尽即停
    requestAnimationFrame(() => {
      if (!this.inFront(tab)) return;
      if (tab.window.pendingCount === 0 && !tab.window.wantsBelow) return;
      const e = tab.streamEl;
      if (
        e.scrollTop <= TabStreamView.TOP_TRIGGER_PX ||
        e.scrollHeight - e.clientHeight <= 1 ||
        !this.contentReachesBottom(tab)
      ) {
        this.fillAbove(tab);
      }
    });
  }

  /**
   * DEV 探针用：active tab 状态一行 JSON（没有 devtools 时 E2E 断言的出口，经 e2e-probe 热键 → fe_perf 日志）。生产不接线，无副作用。
   * 含三个账本的条数：`branchOff`（后端给的主线外清单）/ `userInputs` / `pending`（秤 6 量它们）。
   */
  debugSnapshot(): string {
    const tab = this.store.activeId !== null ? this.store.tabs.get(this.store.activeId) : undefined;
    if (!tab) return JSON.stringify({ active: null });
    const el = tab.streamEl;
    const statusText = document.getElementById("status-bar")?.textContent ?? "";
    return JSON.stringify({
      sid: tab.sessionId.slice(0, 8),
      scrollTop: Math.round(el.scrollTop),
      scrollHeight: el.scrollHeight,
      clientHeight: el.clientHeight,
      distBottom: Math.round(el.scrollHeight - el.scrollTop - el.clientHeight),
      // 秤 6 的三个账本(`pending` 本来就在,不重复开一个字段):
      // ① `TailWindow.pending` —— 还没上屏的整条 payload,**这一份是真的文本驻留**
      pending: tab.window.pendingCount,
      // ② 主线外清单的条数（后端给的整份 id 集合，不含正文）
      branchOff: tab.branchFolder.offCount,
      // ③ 大纲的条数 —— 清单问后端要，前端只留面板上那几行（每行一份 80 字摘要）
      userInputs: tab.outline.count,
      midBuffer: tab.midBatchBuffer.length,
      // 〔骨架〕接上没有 · 索引总条数 · 还在占位里的行数 · 占位块数（`timeline` 里含占位条目）
      skeleton: tab.skeleton
        ? {
            rows: tab.skeleton.ledger.count,
            pendingRows: tab.skeleton.pendingRows,
            gaps: tab.skeleton.gapCount,
          }
        : tab.skeletonFetch,
      timeline: tab.timeline.size,
      foldWraps: tab.stream.contentElement.querySelectorAll(":scope > .branch-fold-wrap").length,
      sentinel:
        tab.stream.contentElement.querySelector(":scope > .stream-more-above")?.textContent ??
        null,
      err: statusText.startsWith("ERR") || statusText.startsWith("REJ") ? statusText : null,
    });
  }

  /**
   * 顶端哨兵：账本非空时置顶「还有 N 条更早消息」，账尽移除。
   * 不是 timeline 实体、没有 data-id（BranchFolder 当它断段，不会被折）；二分插入的锚点恒为 timeline 元素，最老卡自然落在哨兵后。
   */
  updateSentinel(tab: Tab): void {
    const content = tab.stream.contentElement;
    let el = content.querySelector(":scope > .stream-more-above") as HTMLElement | null;
    const n = tab.window.pendingCount;
    // 账本空了：下面还可能有（按行号取）⇒ 哨兵说的是「取」那一格的状态。
    const below = tab.window.belowState;
    const floor = tab.window.floorSeq;
    const belowText =
      n > 0 || floor === null || floor <= 0
        ? null
        : below.kind === "maybe"
          ? copyText("tabStreamView.sentinel.more")
          : below.kind === "fetching"
            ? copyText("tabStreamView.sentinel.loading")
            : below.kind === "failed"
              ? copyText("tabStreamView.sentinel.failed", { reason: below.reason })
              : null;
    // 〔骨架〕接上了 ⇒ 占位本身就是「上面还有」，哨兵退场
    if ((n === 0 && belowText === null) || tab.skeleton) {
      el?.remove();
      return;
    }
    if (!el) {
      el = document.createElement("div");
      el.className = "stream-more-above";
      content.prepend(el);
    }
    el.textContent = n > 0 ? copyText("tabStreamView.sentinel.moreCount", { n }) : (belowText ?? "");
  }

  /**
   * 主人（`TabManager`）拆掉：冷读排班停、改列宽之后的空闲补估撤掉挂着的回调，每个 tab 照关掉那样拆（在途的读回来后不许回写）。
   * 之后回来的读不再排下一趟、不碰 `window`。
   */
  dispose(): void {
    this.cold.stop();
    this.settleSlot.stop();
    this.settling = [];
    for (const t of [...this.store.tabs.values()]) this.disposeTab(t);
  }

}

/** 视口里第一张看得见的卡（流的顶层子节点里、底边在视口上沿之下的第一张；切显隐时钉它）。 */
function firstVisibleCard(scroller: HTMLElement): HTMLElement | null {
  const top = scroller.getBoundingClientRect().top;
  const content = scroller.querySelector<HTMLElement>(".stream-content") ?? scroller;
  for (const el of Array.from(content.children)) {
    if (!(el instanceof HTMLElement) || el.classList.contains("card-injected")) continue;
    const r = el.getBoundingClientRect();
    if (r.height > 0 && r.bottom > top) return el;
  }
  return null;
}
