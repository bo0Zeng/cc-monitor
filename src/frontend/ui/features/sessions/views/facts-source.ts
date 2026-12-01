/**
 * 会话事实的数据源：问后端要，不在前端攒。分叉血缘 · 改动文件集 · agent 列表 · 最新 usage 由后端读一遍文件出成品
 * （`history-facts`，`session-reads.ts` 第五问），判定与累加只在后端（前端攒的话到达序不是对话序、F5 之后不完整、每个 tab 各一份）。
 * 本类只做调用方那一侧的事。
 *
 * # 形状（形照大纲的 `OutlineSource`）
 *
 * 一个 tab 一份。它只记：上一份成品（成品不读、不改、不合并）· 在途与否 · 失败了几次。
 *
 * - `refresh()`：只交路径，要回此刻的整份成品（接着上一次算由那台后端按路径记着）。在途时再叫 ⇒ 这一趟回来后**只补一趟**。
 * - 要不到：结构性（`oldBackend`：对面不认这条命令）⇒ 不再要；瞬时 ⇒ 下一次触发再要，连续 [`MAX_TRANSIENT_FAILURES`] 次按结构性。
 *   手上已经有成品时瞬时失败**不动它**；放弃了、或一份都还没要到 ⇒ `unavailableReason` 非空（宿主据此出声）。
 *
 * # 什么时候要（由宿主决定，本类不起定时器）
 *
 * 宿主（`tab-stream-view.ts`）：一行新记录到了且不在批期 ⇒ 要；批结束 ⇒ 凡是「没要过或又长了」的 tab 都要
 * （不只 active：分叉 `↳` 在 tab 栏上、监控板每格都显示 context% 与 agent 数）。
 */
import type { Machine } from "../../../ipc/origin";
import { readSessionFacts, type FactsResult, type SessionFacts } from "../session-reads";
import type { OutlineFailure } from "../session-reads";
import { MAX_TRANSIENT_FAILURES } from "../record/views/outline-source";

/** 这份事实问的是哪台机器上的哪份会话（上限表住那台的偏好，不随请求交）。拿不到（tab 还没收到路径）⇒ `null`，这一趟不要。 */
export type FactsWhere = () => { origin: Machine; jsonlPath: string } | null;

/** 事实到了 / 可不可用变了 —— 宿主据此落到 tab 上、刷界面。 */
export interface FactsSink {
  /** 要到了一份新的成品（整份，不是增量）。 */
  facts(f: SessionFacts): void;
  /** 可不可用变了：`null` = 可用；非空 = 要不到的原因（放弃了，或一份都还没要到）。 */
  availability(reason: string | null): void;
}

export class FactsSource {
  private last: SessionFacts | null = null;
  private inflight: Promise<void> | null = null;
  private again = false;
  /** `reset()` 一次加一；在途那趟回来发现代数变了 ⇒ 结果作废（关 tab 之后不许回写）。 */
  private gen = 0;
  private fetched = false;
  private stale = false;
  private gaveUp = false;
  /** 放弃是因为对面不认这条命令（`revive` 不清这一种）。 */
  private structural = false;
  private transientFailures = 0;
  private reason: string | null = null;

  constructor(
    private readonly where: FactsWhere,
    private readonly sink: FactsSink,
  ) {}

  /** 没要过、或之后又长了（且没放弃）⇒ `true`。 */
  get needsFetch(): boolean {
    return !this.gaveUp && (!this.fetched || this.stale);
  }

  /** 要到过至少一份成品。 */
  get everArrived(): boolean {
    return this.last !== null;
  }

  /** 要不到的原因（`null` = 可用或还没问过）。 */
  get unavailableReason(): string | null {
    return this.reason;
  }

  /** 这份会话又长了（宿主每收一行调一次，O(1)）。只记一笔，不去要。 */
  markStale(): void {
    this.stale = true;
  }

  /**
   * 这条会话的事实变了（又长了 · 状态变了 · 需手动变了 · 上限表换了）：记要再问；瞬时失败到上限而放弃的，清零重问
   * （对面不认这条命令那种放弃不清）。
   */
  revive(): void {
    this.stale = true;
    if (this.gaveUp && !this.structural) {
      this.gaveUp = false;
      this.transientFailures = 0;
    }
  }

  /** `stay` ＝ 停留那一下的再问（不是又有了新东西）：那一趟瞬时失败不算进上限。 */
  refresh(opts: { stay?: boolean } = {}): Promise<void> {
    if (this.gaveUp) return Promise.resolve();
    if (this.inflight) {
      this.again = true;
      return this.inflight;
    }
    const run = this.run(opts.stay === true).finally(() => {
      this.inflight = null;
      if (this.again) {
        this.again = false;
        void this.refresh();
      }
    });
    this.inflight = run;
    return run;
  }

  /** 关 tab：清空，在途那趟作废。 */
  reset(): void {
    this.gen++;
    this.last = null;
    this.fetched = false;
    this.stale = false;
    this.gaveUp = false;
    this.structural = false;
    this.transientFailures = 0;
    this.again = false;
    this.reason = null;
  }

  private async run(stay: boolean): Promise<void> {
    const where = this.where();
    if (!where) return;
    const gen = this.gen;
    this.stale = false;
    const res: FactsResult = await readSessionFacts(where.origin, where.jsonlPath);
    if (gen !== this.gen) return;
    this.fetched = true;
    if (!res.available) {
      this.failed(res.failure, res.reason, stay);
      return;
    }
    this.transientFailures = 0;
    this.last = res.facts;
    this.setReason(null);
    this.sink.facts(res.facts);
  }

  /** 要不到：结构性 ⇒ 放弃；瞬时 ⇒ 记一次（停留再问那一趟不记）、下一次触发再要（到上限放弃，事实再变时 [`revive`] 清零）。 */
  private failed(failure: OutlineFailure, reason: string, stay: boolean): void {
    this.structural = failure === "oldBackend";
    if (!this.structural) {
      if (!stay) this.transientFailures++;
      if (this.transientFailures < MAX_TRANSIENT_FAILURES) {
        this.stale = true; // 下一个触发点还算「要」
        if (this.last === null) this.setReason(reason); // 手上已有成品 ⇒ 不动它、不出声
        return;
      }
    }
    this.gaveUp = true;
    this.setReason(reason);
  }

  private setReason(reason: string | null): void {
    if (this.reason === reason) return;
    this.reason = reason;
    this.sink.availability(reason);
  }
}
