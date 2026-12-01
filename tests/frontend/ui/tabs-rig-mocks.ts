/**
 * 标签页那几份判据（`tabs*.vitest.ts` · `tab-bar-*.vitest.ts` · `tab-groups-backend.vitest.ts`）共用的替身：把重协作者 / IPC 换成空壳，
 * 让真 `TabManager` 能在 jsdom 下实例化（不拉渲染栈 / IPC）。
 *
 * ⚠ 调用方必须走**异步动态 import** 的工厂（`vi.mock` 被提升到所有 import 之上，直接引用静态 import 进来的名字会踩 TDZ）：
 * ```ts
 * vi.mock("../../../src/frontend/ui/features/sessions/record/stream", async () => (await import("./tabs-rig-mocks")).stream());
 * ```
 * 动态 import 拿到的是同一个模块实例 ⇒ 判据里静态 import 的 {@link f15} · {@link ONE_DONE} 与替身里的是同一份。
 */
import { vi } from "vitest";

/**
 * ★ **「每行调了几次」要可测** —— 折叠层的替身带计数器（`cardsAdded` · `rebuildNow` · 收到的主线外清单），
 * `renderContentRecord` 的替身真往 timeline 里塞（否则 `inserted` 恒假，计数恒零）。
 */
export const f15 = {
  cardsAdded: 0,
  rebuildNow: 0,
  setList: [] as string[][],
  /**
   * ★ `renderContentRecord` 的**保真默认实现**（往 timeline 里塞一条）。
   *
   * 有几处判据会临时改这个替身的实现，改完再「恢复」—— 恢复一律用本函数，别手写 `() => {}`
   * （那不是「恢复」，是把量具换成空壳：之后所有判据里 `inserted` 都恒假）。
   */
  insertingRender: (payload: { seq: number }, _ctx: unknown, sink?: { timeline?: { insert?: (e: unknown) => void } }) => {
    sink?.timeline?.insert?.({
      seq: payload.seq,
      element: document.createElement("div"),
      kind: "card",
    });
  },
};

/** 单个菜单的「杀」交本机后端一项的那一批（`sessions-batch`，与批量同一条）那一份回包。 */
export const ONE_DONE = { results: [], said: "S-已结束", failed: false, lines: [] as string[], copyDetail: "", windows: [] };

export const tauriCore = () => ({ invoke: vi.fn().mockResolvedValue(undefined) });
export const opener = () => ({ openPath: vi.fn().mockResolvedValue(undefined) });

export const stream = () => ({
  MessageStream: class {
    contentElement = document.createElement("div");
    park(): void {}
    constructor(_root: HTMLElement) {}
    insertNode(): void {}
    batchInsert(fn: () => void): void {
      fn();
    }
    scrollToBottom(): void {}
    dispose(): void {}
  },
});

export const recordTimeline = () => ({
  RecordTimeline: class {
    constructor(_s: unknown) {}
    /** 判据可写：中部插入判定读它（真实现 ＝ 最高已渲染 seq）。 */
    _maxSeq = Number.NEGATIVE_INFINITY;
    /**
     * ★ `size` 必须真会涨 —— 否则 `inserted`（`timeline.size > beforeSize`）恒假，
     * 「后台 tab 每来一行刷一次 tab bar」这条性质任何判据都看不见（量具把它测没了）。
     * 只补「进来几条」这一个维度，不复刻真实现的去重 / 排序（那是 record-timeline 自己的判据）。
     */
    _seqs = new Set<number>();
    insert(e: { seq: number }): void {
      this._maxSeq = Math.max(this._maxSeq, e.seq);
      this._seqs.add(e.seq);
    }
    removeByElement(): void {}
    dispose(): void {}
    get size(): number {
      return this._seqs.size;
    }
    get maxSeq(): number {
      return this._maxSeq;
    }
  },
});

export const branchFold = () => ({
  BranchFolder: class {
    constructor(_el: unknown) {}
    offCount = 0;
    setList(list: { off: readonly string[] }): void {
      f15.setList.push([...list.off]);
      this.offCount = list.off.length;
    }
    // 计数，不做事 —— 量的是「被调了几次」，不是它做了什么。
    cardsAdded(): void {
      f15.cardsAdded++;
    }
    unwrapAll(): void {}
    rebuildNow(): void {
      f15.rebuildNow++;
    }
    dispose(): void {}
  },
});

/**
 * 两段式入口（routeMeta 判 meta / renderContentRecord 建卡）：替身按 `record.t` 粗判 consumed / content，与真实现语义对齐；
 * ★ `renderContentRecord` 必须**真往 timeline 里塞**（一条记录 = 一个 seq，与真实现同：一条记录至多一张卡）。
 */
export const renderStreamRecord = () => ({
  routeMeta: vi.fn((payload: { record?: { t?: string } }) => (payload.record?.t === "title" ? "consumed" : "content")),
  renderContentRecord: vi.fn(f15.insertingRender),
});

/** 启动管线读数换成 spy：判的是冷起补读那一趟调到了哪几处（读数本身住 `startup-perf.vitest.ts`）。 */
export const startupPerf = () => ({
  noteFirstBatch: vi.fn(),
  noteHistoryArrived: vi.fn(),
  noteHistoryFed: vi.fn(),
  noteColdFilled: vi.fn(),
  emitPerfSummary: vi.fn(),
});

export const cards = () => ({ reconcilePendingToolResults: vi.fn(() => []) });
export const subagent = () => ({ isAgentTool: () => false });
export const tasksPanel = () => ({ fetchSessionTasks: vi.fn().mockResolvedValue([]) });
export const toast = () => ({ toast: vi.fn(), undoToast: vi.fn(), failToast: vi.fn(), noteMessage: vi.fn(), recentToasts: vi.fn(() => []) });

/** 恢复交那台（`session-open`）换成 spy：判的是交了什么；那台怎么判住后端判据，发 · 说 · 开窗住 `session-open.vitest.ts`。 */
export const sessionOpen = <T extends object>(real: T) => ({ ...real, openSession: vi.fn().mockResolvedValue(true) });

/** 单个菜单的「杀」：判的是单个那一侧交了什么、拿到回包之后做什么；合那一句住后端判据，交法住 `tab-batch-run.vitest.ts`。 */
export const tabBatchRun = <T extends object>(real: T) => ({ ...real, askSessions: vi.fn(async () => ONE_DONE) });

/** ↗ 浮层［更新］就地部署：部署那一处住 `backend-deploy.ts`（它自己的判据住 `backend-deploy.vitest.ts`），这里换成 spy。 */
export const backendDeploy = () => ({ updateBackendOf: vi.fn() });

export const behavior = () => ({ getBehavior: vi.fn().mockResolvedValue({ resumeCommand: "cct" }) });
