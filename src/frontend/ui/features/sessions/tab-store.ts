/**
 * 会话状态账。
 *
 * tab 集合 · 开的先后 · 当前 tab · 是否在重放批里 · 早于 tab 到达的脸与名字暂存 · 不可 attach 的 sid · 账号快照 · 任务快照 —— **收进一处**；
 * 「tab 集合变了」这件事**只有一份订阅**（`subscribe` / `notify`），宿主（状态栏、空态）挂在这上面。
 *
 * 零 DOM、零 IPC：它只存东西、只做「新 tab 落在哪一格」这类纯顺序运算。谁什么时候改它、
 * 改完要刷哪块界面，是 `TabManager`（组装根）与各视图的事。
 */
import type { TasksList } from "../../generated/sessions/TasksList";
import type { SessionFace } from "../../generated/SessionFace";
import type { Tab, TabsSummary } from "./tab-model";
import { Slice } from "../../app-store";
import { dotOf, needsOf } from "./session-face";
import type { UsageFact } from "./session-reads";

/** 当前 tab 那一格对外的样子：HUD 要的 usage 与「会话事实要不到」的原因。 */
export interface ActiveView {
  sid: string | null;
  /** 当前 tab 的标题（`Tab.title`，核心写好的整行）：改了名会话头 · 窗口标题跟着刷（不带它 ⇒ 同值不通知，会话头停在旧名）。 */
  title: string | null;
  /** 当前会话的用量与上下文（后端那一份成品，照抄）。 */
  usage: UsageFact | null;
  /** 会话事实要不到的原因（`null` = 可用）。 */
  unavailable: string | null;
  /** 当前 tab 的项目目录（`Tab.projectDir`，后端给的那一格；独立窗口的顶栏标题读它）。 */
  projectDir: string | null;
  /** 当前会话的模型写给人看的字（`Tab.modelText`，后端那一格；HUD 浮层里那一句照抄）。 */
  modelText: string | null;
  /** 当前会话跑在哪个号下（那台在脸上说的；没说 ⇒ `null`）：状态栏账号按钮读它。 */
  account: string | null;
}

const NO_ACTIVE: ActiveView = { sid: null, title: null, usage: null, unavailable: null, projectDir: null, modelText: null, account: null };
const sameActive = (a: ActiveView, b: ActiveView): boolean =>
  a.sid === b.sid &&
  a.title === b.title &&
  JSON.stringify(a.usage) === JSON.stringify(b.usage) &&
  a.unavailable === b.unavailable &&
  a.projectDir === b.projectDir &&
  a.modelText === b.modelText &&
  a.account === b.account;
const sameSummary = (a: TabsSummary, b: TabsSummary): boolean =>
  a.total === b.total && a.faces === b.faces;

/**
 * **「各台都报完了」那一刻**（会话流的 `listed` 格）：迁旧分组 · 「启动时记住的那一格」没等到就明说，都只认这一处。
 *
 * 每台一条会话流。「各台都报完」是本机后端照它的机器表算的（`FleetLines.allListed`，随 `changed {empty}` 推），与会话流不同路；
 * 别的台那条流上它自己的宣告与「报完了」可能还在路上（就绪点重放一条订阅接一条交）。
 * ⇒ 后端说过、**而且**订着的每一台都在自己那条流上报完了，才算那一刻；回调一次。
 */
export class AllListed {
  /** 订着会话流的那几台；空 ⇒ 只等后端那一刻（查看窗等不订整台的）。 */
  private machines: string[] = [];
  /** 在自己那条流上报完了的那几台。 */
  private readonly seen = new Set<string>();
  /** 后端说过「各台都报完」。 */
  private backendSaid = false;
  private fired = false;

  /** `onSettled`：那一刻（只一次）。 */
  constructor(private readonly onSettled: () => void) {}

  /** 订的那几台换了（起步 · 机器表变了）。摘掉的正是唯一没报完的那台 ⇒ 当场算。 */
  setMachines(origins: readonly string[]): void {
    this.machines = [...origins];
    this.check();
  }

  /** 那台在自己那条流上报完了（那条流上来了一格 `listed`）。 */
  reported(origin: string): void {
    this.seen.add(origin);
    this.check();
  }

  /** 本机后端说各台都报完了（`FleetLines.allListed`）。 */
  backendSays(): void {
    this.backendSaid = true;
    this.check();
  }

  /** 那一刻到了没有。 */
  get settled(): boolean {
    return this.backendSaid &&this.machines.every((o) => this.seen.has(o));
  }

  private check(): void {
    if (this.fired || !this.settled) return;
    this.fired = true;
    this.onSettled();
  }
}

export class TabStore {
  readonly tabs = new Map<string, Tab>();
  /** 这扇窗开着的 sessionId，照开的先后（与 this.tabs.keys() 顺序一致但避免每次 Array.from）；栏上的先后不在这里。 */
  orderedIds: string[] = [];
  activeId: string | null = null;
  /** 是否在批模式（启动重放期间）：惰性高亮、旧记录收纳不建卡。 */
  inBatch = false;
  /** 每个 sid 当前的任务清单（`tasks-list` 的成品；ensureTab 拉初次快照，之后按通道的任务变更重问）。切 Tab 时把那个 sid 的快照喂给 TasksPanel。 */
  readonly tasksBySid = new Map<string, TasksList>();
  /** 脸早于建 Tab 到（那台说的会话还没有 Tab）⇒ 暂存，建 Tab 时落实；同一 sid 后到的覆盖先到的。 */
  readonly pendingFace = new Map<string, SessionFace>();
  /** Tab 还没建时先到的名字（`updateName`），建 Tab 时落实。 */
  readonly pendingName = new Map<string, { label: string; title: string }>();

  /** 「tab 集合变了」那一格。建在唯一的 pub-sub 原语上（`app-store.ts::Slice`），同值不通知。 */
  private readonly tabsSlice = new Slice<TabsSummary>({ total: 0, faces: "" }, sameSummary);

  /** 「当前 tab 变了」那一格（切 tab · 当前 tab 的 usage / 事实可用性变了都写这里；HUD 订阅它）。 */
  readonly active = new Slice<ActiveView>(NO_ACTIVE, sameActive);

  /** 订阅「tab 增 / 减 / 状态变」（状态变：活性 · 点 · 在等什么 · 在跑哪一步）。返回退订函数。 */
  subscribe(listener: (summary: TabsSummary) => void): () => void {
    return this.tabsSlice.subscribe(listener);
  }

  /** 此刻的摘要：总数 ＋ 每个 tab 那一串（只拿来比变没变）。 */
  summary(): TabsSummary {
    const faces: string[] = [];
    for (const t of this.tabs.values()) {
      // 需手动那一份：种类 ＋ 挂着的请求（答题块按它换）＋ 只能在终端里答那一句 —— 种类不变、请求挂上 / 答掉也要通知。
      const n = needsOf(t);
      // 隐藏那一格 · 血缘：会话头的「已隐藏」「由 X 启动」「子会话 N」跟着换。
      const lin = t.lineage ? `${t.lineage.startedBy?.sid ?? ""}\u0002${t.lineage.children.map((c) => `${c.sid}:${c.face.dot}:${c.hidden?.by ?? ""}`).join(",")}` : "";
      faces.push(`${t.sessionId}\u0001${dotOf(t)}\u0001${t.face?.line ?? ""}\u0001${n?.kind ?? ""}\u0001${n?.ask?.id ?? ""}\u0001${n?.manualText ?? ""}\u0001${t.pending[0]?.name ?? ""}\u0001${t.hidden?.said ?? ""}\u0001${lin}`);
    }
    return { total: this.tabs.size, faces: faces.join("\u0000") };
  }

  /** 通知订阅者（摘要没变 ⇒ 不通知）。 */
  notify(): void {
    this.tabsSlice.set(this.summary());
  }

  /**
   * 新 tab 落位：追加到末尾（只是这扇窗开着的先后）。栏上画在哪 · 排第几照组的账那一份 `bar`（`TabBarPrefs.rows`），不在这里排。
   * bg 会话与普通 tab 走同一条落位，零处按 kind 分叉（不自动归组；`tests/frontend/ui/bg-flat.vitest.ts` 钉着）。
   */
  placeInOrder(tab: Tab): void {
    this.orderedIds.push(tab.sessionId);
  }
}
