/**
 * 标签页栏视图：栏顶一排（新建 · 历史 · 设置 · ⋯，宿主交进来）· 「待答请求 N」·「需手动 N」两颗 · 机器离线条 · 列表（分组 ＋ 每个会话一行）。
 *
 * 一行：状态点 · 窄窗两字母 · 机器徽标（远端）· 项目名 ＋ 标题（后台多一个齿轮）· 行尾（等批准 / 未读数 · 停发 ·
 * 与默认不同的账号头像 · 图钉）· 悬停时盖在行尾的动作（⋯ · 关闭）。悬停卡（kit 悬停提示的卡式）锚在行右侧。
 * 一句话怎么写全从 `session-face.ts` 取（状态点 · 状态句 · peek · 需手动）；这里只排。
 *
 * 只画、只把用户手势转交出去：点按钮切 tab、按下起拖、右键开菜单、子动作按钮 —— 做事的都经
 * `TabBarViewHost` 交给宿主（路由 / 拖拽 / 菜单 / 会话动作），本文件不 import 它们。
 * 读的状态：`TabStore`（tab 集合 · 顺序 · 当前 tab · 账号快照）与 `TabBarPrefs`（集合）。
 */
import qs from "./tab-hold.module.css";
import type { SessionAccountReply } from "../../generated/accounts/SessionAccountReply";
import { appStore, holdOf } from "../../app-store";
import { accountAvatarEl, accountColorOf } from "../../account-color";
import type { TabGroup } from "./tab-bar-prefs";
import type { GroupCount } from "../../generated/sessions/GroupCount";
import type { Allow } from "../../generated/Allow";
import { isHiddenIn, isHiddenKind, subtreeEnd, type Row, type RowRect } from "./tab-drop";
import { lightOf } from "./session-status";
import { canReattach, closesQuietly, frontBlocked, isEnded } from "./face-can";
import type { Tab } from "./tab-model";
import type { TabStore } from "./tab-store";
import type { TabBarPrefs } from "./tab-bar-prefs";
import { dispatcher, KeybindingDispatcher, type OverlayHandle } from "../../keybindings/registry";
import type { ActionId } from "../../keybindings/actions";
import rs from "./tab-group-rename.module.css";
import { copyText } from "../../copy-table";
import { morph, place } from "../../kit/morph";
import { icon } from "../../kit/icon";
import { paintDot, statusDot } from "../../kit/status-dot";
import { countBadge, tag, kbd } from "../../kit/badge";
import { attachTooltip, delegateTooltip } from "../../kit/tooltip";
import { openMenu, type MenuAnchor, type MenuItem } from "../../kit/menu";
import { closePopover, openPopover, popoverOpenOn, swapPopoverContent } from "../../kit/popover";
import { planRows, renderNeedsPanel, waitingNow, type PanelFacts } from "./asks/needs-panel";
import { columnFace, type NeedsBook, type NeedsCol } from "./asks/needs-book";
import type { ManualItem } from "../../generated/sessions/ManualItem";
import type { Machine } from "../../ipc/origin";
import { openSettingsWindow } from "../../open-settings";
import { accountOf } from "../../settings-dest";
import { foldCaret } from "../../kit/fold";
import { commitRename, editOver, mountInline, renameTab } from "./tab-rename";
import { abbrOf, dotOf, needsOf, nextNeedsStep, peekLine, stateLine, stateWord } from "./session-face";
import type { MachineState } from "../../generated/MachineState";
import type { MachineFix } from "../../generated/MachineFix";
import type { LocalBackend } from "../../generated/LocalBackend";
import { MachineStrip } from "../../machine-strip";

/** TabButton 的 DOM 引用：refreshTabBar 局部更新依赖这些 ref 避免重新创建 button */
export interface TabButtonRefs {
  root: HTMLButtonElement;
  /** 状态点（kit 的 status-dot）。 */
  dot: HTMLSpanElement;
  /** 窄窗那一格的两个字母。 */
  abbr: HTMLSpanElement;
  /** 远端的机器徽标（本机藏着）。 */
  machine: HTMLSpanElement;
  /** 标题那一行（核心写好的整行，照抄）。 */
  label: HTMLSpanElement;
  /** 行尾「等批准 / 等回答 / 需手动」（琥珀字，换掉未读数）。 */
  needs: HTMLSpanElement;
  badge: HTMLSpanElement;
  /** 额度：被卡住的会话标题后那一格红字 `✕ 5h`（能发时藏着）。 */
  /** 账号徽章（该会话属于哪个账号；本机会话不显示，未知显 —）。 */
  acctBadge: HTMLSpanElement;
  /** 停发的会话标题后琥珀字 `停发`（与「等批准」同位）。 */
  holdBadge: HTMLSpanElement;
  /**
   * 📌 角标。**纯展示，不可点** —— 与 `.tab-badge`（未读数）同族。
   * 固定是右键菜单那一项的事；这里再放一个能点的东西就是同一个动作两个入口。
   */
  pinBadge: HTMLSpanElement;
  /** 行尾 ↗ 拉前：一直在，做不了灰着（`aria-disabled`，`data-why` 是悬停那一句）。 */
  frontBtn: HTMLSpanElement;
  /**
   * 这颗按钮上次**画出去的样子**（class 开关 ＋ title ＋ 标题 ＋ 未读数拼成一串）。
   * 一样 ⇒ `updateTabButton` 一个 DOM 都不写。按**输出**比而不是按输入比：输入散在 store 的好几张表里，
   * 漏一个就是静默不刷；输出只有这几项。`null` = 还没画过。
   */
  drawn: string | null;
  /**
   * 账号徽章上次画出去的样子：`""` = 藏着（`createTabButton` 建出来就是藏着的，所以初值是 `""`
   * 而不是 `null` —— 新 tab 没有账号时一个 DOM 都不写）；否则是「账号名 · 幽灵态 · 提示」拼成的一串。
   */
  acctDrawn: string;
}

/** tab 栏上的手势要交给谁（全是回调）。 */
export interface TabBarViewHost {
  /** 整刷 tab 栏的入口（`TabManager.refreshTabBar`：先过拖拽守卫再调本类 `refresh`）。 */
  refreshTabBar(): void;
  /** 组的菜单「关闭组里已结束的」：一次关掉、给一条可撤的 toast。 */
  closeEndedIn(gid: string): void;
  /** × / 中键：关（只关得掉已结束的）。 */
  closeTab(sid: string): void;
  /** 点按钮：手动切 tab。 */
  switchTo(sid: string): void;
  /** 从在等人的入口（两个「下一个」· 栏顶两颗的浮层 · 标签上那颗在等人的点）跳过去：切 tab、焦点进答题块。 */
  answerAt(sid: string): void;
  /**
   * 点按钮时的多选（`tab-selection.ts`）：`plain` 单击（清多选、随后切 tab）· `toggle` Ctrl 单击 · `range` Shift 单击 ·
   * `clear` 单击条上空白。
   */
  pick(sid: string | null, how: "plain" | "toggle" | "range" | "clear"): void;
  /** 这个 tab 在不在多选里（画 `.selected`）。 */
  isSelected(sid: string): boolean;
  /** 左键按下：候选拖拽。 */
  beginDrag(e: MouseEvent, sid: string, root: HTMLElement): void;
  /** 拖完那一下的 click 不切 tab（一次性消费）。 */
  takeSuppressedClick(sid: string): boolean;
  /** 按住组头：候选拖整个组。 */
  beginGroupDrag(e: MouseEvent, gid: string, head: HTMLElement): void;
  /** 拖整组完那一下的 click 不收展、不改名（一次性消费）。 */
  takeSuppressedHeadClick(gid: string): boolean;
  /** 右键：开这个 tab 的菜单。 */
  openMenu(e: MouseEvent, sid: string): void;
  /** 栏里键盘 Space：选中 / 取消（同 Ctrl 点）。 */
  toggleSelect(sid: string): void;
  /** 行尾「更多」：开这个 tab 的菜单（锚在那颗按钮上）。 */
  openMenuAt(anchor: HTMLElement, sid: string): void;
  /** 行尾 ↗：拉前（把它住的那个终端窗口拉到前面）。 */
  front(sid: string): void;
  /** 栏底机器条那一行的修法（重新连接 · 连接设置 · 更新 …）。 */
  fixMachine(origin: string, fix: MachineFix): void;
  /** 组的菜单「在计划中查看本组接手的块」：开计划页按这一组筛块（组员照栏里的先后）；没挂 ⇒ 菜单里不出这一项。 */
  planForGroup?(gid: string, name: string, members: readonly { origin: string; sid: string }[]): void;
}

/** 一个组在栏里的那几块（组头各格 ＋ 组员列表）；`drawn` ＝ 组头上次画的样子（没变就不写）。 */
interface GroupEls {
  wrap: HTMLElement;
  head: HTMLElement;
  list: HTMLElement;
  caret: HTMLElement;
  name: HTMLElement;
  count: HTMLElement;
  sum: HTMLElement;
  mini: HTMLElement;
  drawn: string;
}

/** 计划那一侧的「需手动」：此刻站在第几条（`NeedsBook.plans()` 的下标；计划页开着且选着那一条，否则 `null`）· 去第几条（计划页选中它那一格）。 */
export interface PlanNeeds {
  at: () => number | null;
  open: (i: number) => void;
}

/** 栏顶两颗的先后：待答请求在前（此刻就能动手的先说）。 */
const NEEDS_COLS: readonly NeedsCol[] = ["answerable", "manual"];

/** 窗口藏着、rAF 停着时，推来的那一刷最多等这么久（毫秒；看得见时 rAF 先到，这一趟见没排着就走）。 */
const HIDDEN_FALLBACK_MS = 250;

/** 栏顶一颗（一列）：按钮 · 数 · 键帽（按当前键位现拼，出现时才拼）· 名字 · 那一列「下一个」的动作。 */
interface NeedsButton {
  el: HTMLButtonElement;
  count: HTMLSpanElement;
  kbd: HTMLSpanElement;
  name: string;
  next: ActionId;
}

/** 建一颗：点（两颗同一个琥珀）· 名字 · 数 · 键帽；先藏着，有才出。 */
function needsButton(col: NeedsCol, next: ActionId): NeedsButton {
  const { dot, name } = columnFace(col);
  const el = document.createElement("button");
  el.type = "button";
  el.className = "tab-needs";
  el.dataset.col = col;
  el.style.display = "none";
  const text = document.createElement("span");
  text.className = "tab-needs-text";
  text.textContent = name;
  const count = document.createElement("span");
  count.className = "tab-needs-count";
  const sp = document.createElement("span");
  sp.className = "tab-bar-head-sp";
  const k = document.createElement("span");
  k.className = "tab-needs-kbd";
  el.append(statusDot(dot, name, "compact"), text, count, sp, k);
  el.setAttribute("aria-haspopup", "dialog");
  el.setAttribute("aria-expanded", "false");
  return { el, count, kbd: k, name, next };
}

/** 栏里的一行（键盘焦点落在哪）：标签页 · 组头。 */
export type FocusRow = { kind: "tab"; sid: string } | { kind: "head"; gid: string };

/** 这个事件落在会打字的框里（组头改名的输入框）⇒ 列表键不管。 */
function isTyping(t: EventTarget | null): boolean {
  return t instanceof HTMLElement && (t.tagName === "INPUT" || t.tagName === "TEXTAREA" || t.isContentEditable);
}

/** 栏收成 44px 时（`tab-bar-fold.ts`）悬停卡宽 260。 */
const folded = (): boolean => document.body.dataset.tabBar === "folded";

/** 组的账给的那一格（`can.rename` · `can.dissolve`）：缺 ＝ 能（这扇窗刚建、本机还没回的组）。 */
const allowed = (a: Allow | undefined): boolean => a === undefined || a.can === "yes";
/** 不能的那一句（后端写好的）；能 ⇒ 没有。 */
const whyNot = (a: Allow | undefined): string | undefined => (a !== undefined && a.can === "no" ? a.why : undefined);

export class TabBarView {
  /** 起步那一批已经画出去了（之后新出现的行淡入）。 */
  private painted = false;
  /** sessionId → button DOM refs，避免 refreshTabBar 每次重建整个 bar */
  readonly tabButtons = new Map<string, TabButtonRefs>();
  /** 每个集合在主栏里的容器（组头 + 成员列表）。 */
  private readonly groupEls = new Map<string, GroupEls>();
  /** 组头 → 组 id（按下组头起拖时从事件找回是哪个组）。 */
  private readonly headGid = new WeakMap<Element, string>();
  // 没有归档抽屉：已结束的 tab（`isEnded`）留在原位变淡（`.tab.ended`）。

  /**
   * 按钮根 → sid。事件委托靠它从 `closest(".tab")` 找回 sid（不往 DOM 上加属性）。
   * `WeakMap`：按钮被摘掉之后这一条跟着它一起被回收，不用另外清。
   */
  private readonly sidOf = new WeakMap<Element, string>();

  /** 栏顶一排：常驻那几颗 ＋ 右端「更多去处 ⋯」（宿主经 [`mountHeadActions`] 交进来）。 */
  private readonly headEl: HTMLDivElement;
  private readonly headActs: HTMLSpanElement;
  private readonly headEnd: HTMLSpanElement;
  /** 「待答请求 N」·「需手动 N」两颗，各管核心合好的一列：有才出（待答请求在前）。 */
  private readonly needsBtns: Record<NeedsCol, NeedsButton>;
  /** 栏底机器条（一行一台没连上的，`machine-strip.ts`）：钉在列表下面、往上长，标签页不跳位。 */
  private readonly strip: MachineStrip;
  /** 列表：分组 ＋ 每个会话一行（滚动的是它）。 */
  readonly listEl: HTMLDivElement;
  /** 起新会话之后的占位标签页那几行（`launch-slot.ts` 往里放）：恒在列表最末。 */
  readonly slotTail: HTMLDivElement;

  constructor(
    private readonly store: TabStore,
    private readonly prefs: TabBarPrefs,
    barEl: HTMLElement,
    private readonly host: TabBarViewHost,
  ) {
    // 事件委托：整条栏的手势只在 `barEl` 上挂（点 · 双击 · 按下 · 右键 · 键按下 / 松开）。子按钮上：
    // ① 按下不起拖、不触发中键关 ⇒ mousedown 先看目标在不在子按钮里；
    // ② click / mousedown 不往上冒到 `document` ⇒ 这里 `stopPropagation()`（`barEl` 与按钮之间只隔组容器，组容器上没有这两个监听）。
    barEl.addEventListener("click", (e) => this.onBarClick(e));
    barEl.addEventListener("dblclick", (e) => this.onBarDoubleClick(e));
    barEl.addEventListener("mousedown", (e) => this.onBarMouseDown(e));
    barEl.addEventListener("contextmenu", (e) => this.onBarContextMenu(e));
    barEl.addEventListener("keydown", (e) => this.onBarKeyDown(e));
    // 菜单 · 命令面板的「改标题」经 `tab-rename.ts` 找到这条栏就地改（一个窗口一条栏）。
    mountInline((tab) => this.renameTabNow(tab));
    // 按钮上的 Space 在松开时点它（会切过去）：栏里 Space 是「选中」，松开那一下也吞掉。
    barEl.addEventListener("keyup", (e) => {
      if (e.key === " " && this.rowOf(e.target) !== null && !isTyping(e.target)) e.preventDefault();
    });
    this.headEl = document.createElement("div");
    this.headEl.className = "tab-bar-head";
    this.headActs = document.createElement("span");
    this.headActs.className = "tab-bar-head-acts";
    const sp = document.createElement("span");
    sp.className = "tab-bar-head-sp";
    this.headEnd = document.createElement("span");
    this.headEnd.className = "tab-bar-head-acts";
    this.headEl.append(this.headActs, sp, this.headEnd);

    this.needsBtns = {
      answerable: needsButton("answerable", "asks.next"),
      manual: needsButton("manual", "manual.next"),
    };
    this.strip = new MachineStrip({ fix: (origin, fix) => this.host.fixMachine(origin, fix) });

    this.listEl = document.createElement("div");
    this.listEl.className = "tab-list";
    this.slotTail = document.createElement("div");
    this.listEl.appendChild(this.slotTail);
    barEl.prepend(this.headEl, this.needsBtns.answerable.el, this.needsBtns.manual.el, this.listEl, this.strip.el);
    // 悬停卡与行尾动作的悬停提示都委托在列表上：一行零个监听器（与点击 / 拖拽同一条规矩）。
    delegateTooltip(this.listEl, ".tab", (el) => {
      const sid = this.sidOf.get(el);
      return sid === undefined ? null : this.hoverCard(sid);
    }, { placement: "right", hold: true, width: () => (folded() ? 260 : 300) });
    // 短提示一组委托在整条栏上：行尾动作 · 栏顶两颗（按 `data-col` 分那一列；窄栏只剩点和数时靠它）。
    delegateTooltip(barEl, ".tab-focus, .tab-more, .tab-close, .tab-needs", (el) => (el.dataset.col !== undefined ? this.needsHint(el.dataset.col as NeedsCol) : actHint(el)));
  }

  /** 栏顶那几颗全局入口（左：新建 · 历史 · 设置；右端：更多去处 ⋯）：宿主建好交进来，这里只摆。 */
  mountHeadActions(buttons: HTMLElement[], end: HTMLElement[]): void {
    this.headActs.replaceChildren(...buttons);
    this.headEnd.replaceChildren(...end);
  }

  /** 一台的状态成品来了 ⇒ 栏底机器条照它摆（没连上 ⇒ 那一行；连上了 ⇒ 摘掉）。 */
  machineChanged(origin: string, m: MachineState): void {
    this.strip.set(origin, m);
  }

  /** 壳那一格（本机后端起没起来）来了 ⇒ 机器条本机那一行照它摆。 */
  localBackendChanged(l: LocalBackend): void {
    this.strip.local(l);
  }

  /**
   * 计划那一侧的「需手动」（计划页挂进来）：此刻站在第几条 · 去第几条。
   */
  plan: PlanNeeds = { at: () => null, open: () => {} };

  /**
   * 「待答请求 · 需手动」的账（宿主挂进来，`needs-book.ts`：各台整份、本机合好两列）· 点会话外那一行开登录抽屉。两颗各读一列；会话外那几项不进「下一个」。
   */
  needs: { book: NeedsBook | null; login: (origin: Machine, item: ManualItem) => void } = { book: null, login: () => {} };

  /**
   * 那一列的下一站（`asks.next` 默认 `Ctrl+J` · `manual.next` 默认不绑）：照核心合好的那一列走（先问一回各台）。
   * 待答请求只绕会话；需手动答不了的会话在前、计划项在后。没有 ⇒ 什么都不做。
   */
  async nextNeeds(col: NeedsCol): Promise<void> {
    const book = this.needs.book;
    if (!book) return;
    await book.again();
    const f = book.facts(col);
    // 站在计划项上只在这一列有计划项时算（待答请求那一列没有）。
    const at = f.plans.length > 0 ? this.plan.at() : null;
    const step = nextNeedsStep(f.sessions.map((x) => x.session.sid), at === null ? this.store.activeId : null, at, f.plans.length);
    if (step === null) return;
    if ("sid" in step) this.host.answerAt(step.sid);
    else this.plan.open(step.plan);
  }

  /** 账 · 计划那一侧变了 ⇒ 重画两颗（浮层开着 ⇒ 原地换内容）。 */
  planNeedsChanged(): void {
    this.updateNeedsStrip();
    this.repaintNeedsPanel();
  }

  /** 点那一颗：开 / 关它那一列的浮层。开的那一下各台重问一次（问回来之前照上一份画）。 */
  toggleNeedsPanel(col: NeedsCol): void {
    const b = this.needsBtns[col];
    if (popoverOpenOn(b.el)) {
      closePopover();
      return;
    }
    const content = this.needsPanel(col, 0);
    openPopover(b.el, content, {
      label: b.name,
      align: "start",
      onClose: () => {
        b.el.classList.remove("is-open");
        this.updateNeedsStrip();
      },
    });
    b.el.classList.add("is-open");
    content.focus();
    void this.needs.book?.again();
  }

  /** 浮层那一份内容（`at` ＝ 键盘选着第几行）。 */
  private needsPanel(col: NeedsCol, at: number): HTMLElement {
    const facts = this.needsFacts(col);
    this.needsDrawn = JSON.stringify(facts);
    const root = this.buildNeedsPanel(facts, at);
    this.needsContent = root;
    return root;
  }

  /** 浮层此刻那一份内容（原地换时从它取选着的那一行）· 画它用的那一份事实（一字不差 ⇒ 不重画）。同一时刻只开一个浮层。 */
  private needsContent: HTMLElement | null = null;
  private needsDrawn = "";

  /** 那一列交给浮层的事实：那一列有什么照账（`NeedsBook.facts`）；没问到的那几台两列都摆（两列都因它说不准）。 */
  private needsFacts(col: NeedsCol): PanelFacts {
    const now = Date.now();
    const book = this.needs.book;
    // 状态那一句照那台写好的会走的那一句（在不在条上一样，`waitingNow`）；标题：条上有它 ⇒ 条上那一份，没有 ⇒ 那台写好的。
    const f = book?.facts(col) ?? { sessions: [], plans: [], manual: [], unreadable: [] };
    const sessions = f.sessions.map((b) => {
      const { origin, session } = b;
      const t = this.store.tabs.get(session.sid);
      return {
        sid: session.sid,
        origin,
        title: t ? t.title : session.label,
        state: waitingNow(b, now),
        what: session.needs.what,
        by: session.needs.ask?.run?.text ?? null,
        manualText: session.needs.manualText ?? null,
      };
    });
    return { col, sessions, plans: planRows(f.plans), manual: f.manual, offline: book?.offline() ?? [], unreadable: f.unreadable, stale: book?.stale() ?? [], sure: book?.sure(col) ?? true };
  }

  private buildNeedsPanel(facts: PanelFacts, at: number): HTMLElement {
    const close = (): void => closePopover();
    return renderNeedsPanel(
      facts,
      {
        answer: (sid) => {
          close();
          this.host.answerAt(sid);
        },
        plan: (i) => {
          close();
          this.plan.open(i);
        },
        login: (origin, item) => {
          close();
          this.needs.login(origin, item);
        },
        toAccount: (origin, account) => {
          close();
          void openSettingsWindow(undefined, accountOf(origin, account));
        },
      },
      at,
    ).root;
  }

  /** 哪一颗的浮层开着；都没开 ⇒ `null`。 */
  private openCol(): NeedsCol | null {
    return NEEDS_COLS.find((c) => popoverOpenOn(this.needsBtns[c].el)) ?? null;
  }

  /** 浮层开着、数据变了 ⇒ 原地换内容（选着的那一行下标照留；焦点留在浮层里）。 */
  private repaintNeedsPanel(): void {
    const col = this.openCol();
    if (col === null) return;
    if (JSON.stringify(this.needsFacts(col)) === this.needsDrawn) return;
    const old = this.needsContent;
    const at = Number(old?.dataset.at ?? 0);
    swapPopoverContent(this.needsBtns[col].el, this.needsPanel(col, Number.isFinite(at) && at >= 0 ? at : 0));
  }

  /** 这个事件落在哪颗 tab 按钮上、是不是落在它行尾的子按钮（⋯ / ×）上。不是 tab 按钮 ⇒ `null`。 */
  private hitOf(e: Event): { sid: string; root: HTMLElement; sub: Element | null } | null {
    const t = e.target as Element | null;
    if (!t || typeof t.closest !== "function") return null;
    const root = t.closest(".tab");
    if (!root) return null;
    const sid = this.sidOf.get(root);
    if (sid === undefined) return null;
    const sub = t.closest(".tab-focus, .tab-close, .tab-more");
    return { sid, root: root as HTMLElement, sub: sub && root.contains(sub) ? sub : null };
  }

  private onBarClick(e: MouseEvent): void {
    const hitCol = e.target instanceof Node ? NEEDS_COLS.find((c) => this.needsBtns[c].el.contains(e.target as Node)) : undefined;
    if (hitCol !== undefined) {
      this.toggleNeedsPanel(hitCol);
      return;
    }
    // 栏顶那一排、栏顶两颗、栏底机器条之外的才算「条上」：点在列表外不清多选。
    if (!(e.target instanceof Node && this.listEl.contains(e.target))) return;
    const hit = this.hitOf(e);
    if (!hit) {
      // 条上空白（不是 tab、不是组头）⇒ 清掉多选。
      const t = e.target as Element | null;
      if (!(t && typeof t.closest === "function" && t.closest(".tab-group-head"))) this.host.pick(null, "clear");
      return;
    }
    const { sid, sub } = hit;
    if (sub) {
      e.stopPropagation();
      if (sub.classList.contains("tab-more")) {
        this.host.openMenuAt(sub as HTMLElement, sid);
      } else if (sub.classList.contains("tab-focus")) {
        // ↗ 拉前；灰着的（脸上说没有窗口可拉 · 还没收到脸）点了不做事，悬停说为什么。
        if (sub.getAttribute("aria-disabled") !== "true") this.host.front(sid);
      } else {
        this.host.closeTab(sid);
      }
      return;
    }
    // 拖拽刚结束的那次 click 不切 Tab（drag-then-release ≠ 选中）。一次性消费。
    if (this.host.takeSuppressedClick(sid)) return;
    if (e.ctrlKey || e.metaKey) {
      this.host.pick(sid, "toggle");
      return;
    }
    if (e.shiftKey) {
      this.host.pick(sid, "range");
      return;
    }
    this.host.pick(sid, "plain");
    const t = this.store.tabs.get(sid);
    const onDot = e.target instanceof Element && typeof e.target.closest === "function" && e.target.closest(".tab-dot") !== null;
    if (onDot && t && needsOf(t)) this.host.answerAt(sid);
    else this.host.switchTo(sid);
  }

  /** 条上的顺序（照组的账那一份 `bar`；整刷就按它摆）。含收着的组里的。Shift 连选 ·「需手动」读它。 */
  visibleOrder(): string[] {
    return this.rows().flatMap((r) => (r.kind === "tab" ? [r.sid] : []));
  }

  /** 数字键 · `]` `[` · 关掉后落到哪走的顺序：同上，但跳过收着的组里的（看不见的不走）。 */
  navOrder(): string[] {
    return this.rows().flatMap((r) => (r.kind === "tab" && r.tucked !== true ? [r.sid] : []));
  }

  /** 栏里从上到下的行（组头 · 标签页；收着的组里的标 tucked）。键盘挪位按它算（`tab-drop.ts::keyMoveTarget`）。 */
  rows(): Row[] {
    return this.prefs.rows();
  }

  /** 事件落在栏里哪一行上（标签页 · 组头）；别处 ⇒ `null`。 */
  private rowOf(target: EventTarget | null): FocusRow | null {
    const t = target as Element | null;
    if (!t || typeof t.closest !== "function" || !this.listEl.contains(t)) return null;
    const tab = t.closest(".tab");
    const sid = tab ? this.sidOf.get(tab) : undefined;
    if (sid !== undefined) return { kind: "tab", sid };
    const head = t.closest(".tab-group-head");
    const gid = head ? this.headGid.get(head) : undefined;
    return gid !== undefined ? { kind: "head", gid } : null;
  }

  /** 焦点此刻在栏里哪一行上；不在栏里 ⇒ `null`。 */
  focusedRow(): FocusRow | null {
    return this.rowOf(document.activeElement);
  }

  /** 把焦点放到这一行上（标签页那颗按钮 · 组头）；那一行不在栏里 / 看不见 ⇒ `false`。 */
  focusRow(row: FocusRow): boolean {
    const el = row.kind === "tab" ? this.tabButtons.get(row.sid)?.root : this.groupEls.get(row.gid)?.head;
    if (!el || !this.listEl.contains(el) || (row.kind === "tab" && this.isHiddenTab(row.sid))) return false;
    el.focus();
    return document.activeElement === el;
  }

  /** 焦点进栏（F6）：落在当前标签页那一行；它在收着的组里 ⇒ 组头；都没有 ⇒ 第一行。 */
  focusBar(): boolean {
    const rows = this.rows();
    const sid = this.store.activeId;
    const cur = rows.find((r) => r.kind === "tab" && r.sid === sid);
    if (cur?.kind === "tab") {
      if (!cur.tucked && this.focusRow({ kind: "tab", sid: cur.sid })) return true;
      // 在收着的组里 ⇒ 看得见的最里面那一层组头（一路往上，头一个没藏着的）。
      for (let i = rows.indexOf(cur) - 1; i >= 0; i -= 1) {
        const r = rows[i];
        if (r.kind === "head" && r.indent < cur.indent && r.tucked !== true && this.focusRow({ kind: "head", gid: r.gid })) return true;
      }
    }
    const first = rows.find((r) => r.tucked !== true);
    return first !== undefined && this.focusRow(first.kind === "tab" ? { kind: "tab", sid: first.sid } : { kind: "head", gid: first.gid });
  }

  private isHiddenTab(sid: string): boolean {
    return this.rows().some((r) => r.kind === "tab" && r.sid === sid && r.tucked === true);
  }

  /**
   * 栏里的列表键（焦点在某一行上；改名的输入框里不管）：↑↓ 走行（组头也是一行；收着的组只走组头）·
   * Enter 切过去 / 收展 · ← → 收展（组员上 ← 跳到组头）· Space 选中。挪位 · 改名 · 菜单键走快捷键表（`tabBar.*` · `tab.context-menu`）。
   */
  private onBarKeyDown(e: KeyboardEvent): void {
    if (e.ctrlKey || e.altKey || e.metaKey || isTyping(e.target) || e.isComposing) return;
    const row = this.rowOf(e.target);
    if (row === null) return;
    const vis = this.rows().filter((r) => r.tucked !== true);
    const at = vis.findIndex((r) => (r.kind === "tab" ? row.kind === "tab" && r.sid === row.sid : row.kind === "head" && r.gid === row.gid));
    const to = (r: Row | undefined): void => {
      if (r) this.focusRow(r.kind === "tab" ? { kind: "tab", sid: r.sid } : { kind: "head", gid: r.gid });
    };
    const head = row.kind === "head" ? this.prefs.collections.find((c) => c.id === row.gid) : undefined;
    switch (e.key) {
      case "ArrowUp":
      case "ArrowDown":
        if (e.shiftKey) return;
        to(vis[at + (e.key === "ArrowUp" ? -1 : 1)]);
        break;
      case "Enter":
        // 组头里的那几颗按钮（⌄ · 名字 · ⋯）上的 Enter 归按钮自己（收展 · 改名 · 开菜单）。
        if (row.kind === "head" && e.target !== this.groupEls.get(row.gid)?.head) return;
        if (row.kind === "tab") {
          this.host.pick(row.sid, "plain");
          this.host.switchTo(row.sid);
        } else this.toggleGroup(row.gid);
        break;
      case "ArrowLeft":
        if (row.kind === "head") {
          if (head && head.collapsed !== true) this.toggleGroup(row.gid);
        } else {
          const gid = this.store.tabs.get(row.sid)?.group ?? null;
          if (gid !== null) this.focusRow({ kind: "head", gid });
          else return;
        }
        break;
      case "ArrowRight":
        if (row.kind !== "head") return;
        if (head?.collapsed === true) this.toggleGroup(row.gid);
        break;
      case " ":
        if (row.kind !== "tab") return;
        this.host.toggleSelect(row.sid);
        break;
      default:
        return;
    }
    e.preventDefault();
    e.stopPropagation();
  }

  /** 量一遍栏里每一行（组头 · 标签页）在纵轴上占的那一段：拖拽判落点用（判定在 `tab-drop.ts::pickDropTarget`）。 */
  measureRows(): RowRect[] {
    return this.rows().map((row) => {
      const el = row.kind === "head" ? this.groupEls.get(row.gid)?.head : this.tabButtons.get(row.sid)?.root;
      // 收着的组里的 · 没画出来的量成高 0（不参与落点）。
      if (!el || row.tucked === true || !this.listEl.contains(el)) return { ...row, top: 0, height: 0 };
      const r = el.getBoundingClientRect();
      return { ...row, top: r.top, height: r.height };
    });
  }

  /** 组 `gid` 的整块 · 组头 · 组员列表（拖拽画目标框 · 点亮那一块 · 拖整组时变暗用）；没有 ⇒ `undefined`。 */
  groupParts(gid: string): { wrap: HTMLElement; head: HTMLElement; list: HTMLElement } | undefined {
    return this.groupEls.get(gid);
  }

  /**
   * 栏上就地改这个标签页的名（`tab-rename.ts`：输入框浮在名字那一格上，前面的目录名不盖）。这一行不在栏上 / 看不见（收着的组里）⇒ `false`（改走对话框）。
   */
  renameTabNow(tab: Tab): boolean {
    const refs = this.tabButtons.get(tab.sessionId);
    if (!refs || !this.listEl.contains(refs.root) || this.isHiddenTab(tab.sessionId)) return false;
    editOver(refs.label, tab.label ?? "", (next) => {
      if (next !== null) void commitRename(tab, next);
    });
    return true;
  }

  /** 双击标签页的标题那一格 ⇒ 就地改名（行尾动作 · 点 · 徽标上的双击不算）。 */
  private onBarDoubleClick(e: MouseEvent): void {
    const t = e.target as Element | null;
    if (!t || typeof t.closest !== "function" || t.closest(".tab-title") === null) return;
    const row = this.rowOf(t);
    const tab = row?.kind === "tab" ? this.store.tabs.get(row.sid) : undefined;
    if (!tab) return;
    e.preventDefault();
    renameTab(tab);
  }

  /** 刚建的组：组头名字框立刻打开、全选（打字即改；Esc 留默认名）。 */
  renameGroupNow(gid: string): void {
    const g = this.groupEls.get(gid);
    if (g) this.beginGroupRename(gid, g.head.querySelector<HTMLElement>(".tab-group-name")!);
  }

  private onBarMouseDown(e: MouseEvent): void {
    const hit = this.hitOf(e);
    if (!hit) {
      // 按住组头（「⋯」除外）⇒ 候选拖整个组。隐藏组的位置是组的账给的（排最后），整组不拖。
      const t = e.target as Element | null;
      const head = t && typeof t.closest === "function" ? t.closest<HTMLElement>(".tab-group-head") : null;
      const gid = head ? this.headGid.get(head) : undefined;
      const pinnedPlace = gid !== undefined && isHiddenIn(this.prefs.collections, gid);
      if (e.button === 0 && head && gid !== undefined && !pinnedPlace && !t!.closest(".tab-group-more")) this.host.beginGroupDrag(e, gid, head);
      return;
    }
    // 子动作按钮自己处理点击：吞掉 mousedown 避免在它们身上起 Tab 拖拽（也不触发下面的中键关）。
    if (hit.sub) {
      e.stopPropagation();
      return;
    }
    if (e.button === 0) {
      // 左键 mousedown：候选 Tab 撕离拖拽（越过阈值才真拖，否则仍是普通 click）。
      this.host.beginDrag(e, hit.sid, hit.root);
      return;
    }
    // 中键点击已结束的 Tab 也关闭（常见 UX）；说不清的只在右键菜单里关
    if (e.button === 1) {
      const t = this.store.tabs.get(hit.sid);
      if (t && closesQuietly(t.face)) {
        e.preventDefault();
        this.host.closeTab(hit.sid);
      }
    }
  }

  /** 右键菜单「在新窗口打开」（双屏 / 并排）。菜单里放哪几项住 `tab-menu.ts`。 */
  private onBarContextMenu(e: MouseEvent): void {
    const hit = this.hitOf(e);
    if (!hit) return;
    e.preventDefault();
    this.host.openMenu(e, hit.sid);
  }

  /**
   * 局部更新策略（避免每次 onLine 都 replaceChildren）：
   *   1. 删除：tabButtons 缓存里有但 orderedIds 已没的 sid → 摘 DOM + 清缓存
   *   2. 创建：orderedIds 里有但缓存没的 sid → createTabButton 一次（含所有 5 个子
   *      元素 + 事件 listener），visibility 全交 CSS 控制
   *   3. 更新：updateTabButton 同步 active / ended / has-unread class · data-light / data-reconnectable 钩子 + label/badge 文本
   *   4. 排序：iterate orderedIds + insertBefore，确保 DOM 顺序 = orderedIds 顺序
   *
   * CSS 配合（styles.css）：
   *   .tab.ended .live-dot { display: none }
   *   .tab:not(.ended) .tab-close { display: none }
   *   .tab .tab-badge { display: none }
   *   .tab.has-unread:not(.active) .tab-badge { display: inline-block }
   */
  refresh(): void {
    // 1. 删（画在栏上的 ＝ 组的账那一份 `bar` 里这扇窗开着的 ＋ 还没进 `bar` 的活标签：`TabBarPrefs.rows`）
    const rows = this.rows();
    const wanted = new Set(rows.flatMap((r) => (r.kind === "tab" ? [r.sid] : [])));
    for (const sid of Array.from(this.tabButtons.keys())) {
      if (!wanted.has(sid)) {
        const refs = this.tabButtons.get(sid)!;
        refs.root.remove();
        this.tabButtons.delete(sid);
      }
    }

    // 2 + 3 + 4. 创建 / 更新 / 排序：照 `bar` 摆好的行一趟摆 —— 组头的块里是它直属的标签与子组的块（缩进照 `bar` 的 `indent`）。
    // 这一份里没有的组 ⇒ 摘掉它的容器（在栏里的最后一个离开 · 解散）。
    const heads = new Set(rows.flatMap((r) => (r.kind === "head" ? [r.gid] : [])));
    for (const [id, g] of this.groupEls) {
      if (!heads.has(id) || !this.prefs.collections.some((x) => x.id === id)) {
        g.wrap.remove();
        this.groupEls.delete(id);
      }
    }
    // 每个容器收一串，再按身份原地摆（kit `place`：顺序没变的一拍零搬动，挪丢的焦点还回去）。
    const top: HTMLElement[] = [];
    const members = new Map<string, HTMLElement[]>();
    const into = (gid: string | null): HTMLElement[] => (gid !== null ? members.get(gid) : undefined) ?? top;
    const cols = new Map(this.prefs.collections.map((c) => [c.id, c]));
    rows.forEach((row, i) => {
      if (row.kind === "head") {
        const col = cols.get(row.gid);
        if (!col) return;
        const sids = rows.slice(i + 1, subtreeEnd(rows, i)).flatMap((r) => (r.kind === "tab" ? [r.sid] : []));
        this.groupElFor(col, sids);
        const g = this.groupEls.get(row.gid)!;
        into(row.parent).push(g.wrap);
        members.set(row.gid, []);
        return;
      }
      const refs = this.buttonFor(row.sid);
      if (refs) into(row.gid).push(refs.root);
    });
    for (const [gid, els] of members) place(this.groupEls.get(gid)!.list, els);
    // 栏底：隐藏组（组的账里排最后的那一组）在占位标签页那几行之后。
    const hid = this.prefs.collections.find(isHiddenKind);
    const hiddenWrap = hid ? this.groupEls.get(hid.id)?.wrap : undefined;
    const body = hiddenWrap ? top.filter((el) => el !== hiddenWrap) : top;
    place(this.listEl, [...body, this.slotTail, ...(hiddenWrap ? [hiddenWrap] : [])]);
    this.updateNeedsStrip();
    this.repaintNeedsPanel();
    // 起步那一批（重放）画完之后，再新长出来的行才淡入。
    if (!this.store.inBatch && this.tabButtons.size > 0) this.painted = true;

    this.store.notify();
  }

  /** 这个会话那一颗按钮：没有就建（建出来之后再长出来的淡入），照此刻的 tab 更新；tab 没了 ⇒ `null`。 */
  private buttonFor(sid: string): TabButtonRefs | null {
    const tab = this.store.tabs.get(sid);
    if (!tab) return null;
    let refs = this.tabButtons.get(sid);
    if (!refs) {
      refs = this.createTabButton(sid);
      this.tabButtons.set(sid, refs);
      // 条上已经有东西之后新出现的一行淡入（起步那一批不算）；减少动效时时长为 0。
      if (this.painted) {
        const el = refs.root;
        el.classList.add("tab-enter");
        el.addEventListener("animationend", () => el.classList.remove("tab-enter"), { once: true });
      }
    }
    this.updateTabButton(refs, sid, tab);
    return refs;
  }

  /** 那一颗的悬停：核心写好的那一列头那一句 ＋ 那一列「下一个」此刻的键（没绑 ⇒ 只那一句）。 */
  private needsHint(col: NeedsCol): string {
    const b = this.needsBtns[col];
    const chord = dispatcher.effectiveChord(b.next);
    const head = this.needs.book?.head(col) ?? b.name;
    return chord ? [head, KeybindingDispatcher.prettyChord(chord)].join(copyText("kit.text.sep")) : head;
  }

  /** 两颗各照自己那一列画。 */
  private updateNeedsStrip(): void {
    for (const col of NEEDS_COLS) this.updateNeedsButton(col);
  }

  /**
   * 一颗（「待答请求 N」/「需手动 N」）：那一列 N ≥ 1 或说不准才出（浮层开着时照留：最后一项刚解决 ⇒ 去掉数字，关了才消失）。
   * 核心说那一列说不准 ⇒ 不带数字、虚线框。读屏名是核心写好的那一列头那一句；右端键帽是那一列「下一个」此刻的键（没绑 ⇒ 不画）。
   */
  private updateNeedsButton(col: NeedsCol): void {
    const b = this.needsBtns[col];
    const book = this.needs.book;
    const n = book?.total(col) ?? 0;
    const unsure = book ? !book.sure(col) : false;
    const open = popoverOpenOn(b.el);
    const hide = n === 0 && !open && !unsure;
    b.el.style.display = hide ? "none" : "";
    if (b.el.classList.contains("is-unknown") !== unsure) b.el.classList.toggle("is-unknown", unsure);
    if (hide) return;
    const chord = dispatcher.effectiveChord(b.next);
    const pretty = chord ? KeybindingDispatcher.prettyChord(chord) : "";
    if (b.kbd.dataset.chord !== pretty) {
      b.kbd.dataset.chord = pretty;
      b.kbd.replaceChildren(...(pretty ? [kbd(pretty)] : []));
    }
    const shown = unsure ? "" : String(n);
    if (b.count.dataset.n !== shown) {
      b.count.dataset.n = shown;
      const badge = unsure ? null : countBadge(n, "warn");
      morph(b.count, badge ? [badge] : []);
    }
    b.el.setAttribute("aria-label", book?.head(col) ?? "");
  }

  /**
   * `refreshTabBar` 的**帧末合批**入口。
   *
   * 排一次位（`tabBarRefreshScheduled`）+ 无 rAF 时 `setTimeout` 兜底，
   * 范式与 `tab-cold-reads.ts` 的 `IdleSlot` 一致（排一个；没有就兜底）。
   * 窗口藏着（最小化 · 被挡）时 rAF 停着：另排一个 `HIDDEN_FALLBACK_MS` 的兜底，先到的那一趟刷，后到的见没排着就走
   * （这一刷连带扇出窗口标题 · 需手动那几处，不能等窗口回到前台）。
   * ⚠ 只给推送那几处用（未读 · 会话脸），别把用户动作触发的调用点也改过来：点了要当场看到。
   */
  private tabBarRefreshScheduled = false;

  scheduleRefresh(): void {
    if (this.tabBarRefreshScheduled) return;
    this.tabBarRefreshScheduled = true;
    const run = (): void => {
      if (!this.tabBarRefreshScheduled) return;
      this.tabBarRefreshScheduled = false;
      // 经宿主刷 —— `TabManager.refreshTabBar`（拖拽守卫在那里）；判据会把它换成计数替身。
      this.host.refreshTabBar();
    };
    if (typeof requestAnimationFrame === "function") {
      // 调度：合批 —— 推送来的未读 · 会话脸排到帧末合批，排一次位
      requestAnimationFrame(run);
      // 调度：合批 —— 窗口藏着时 rAF 停着的兜底：一次性，先到的那一趟刷，另一趟见没排着就走
      window.setTimeout(run, HIDDEN_FALLBACK_MS);
    } else {
      // 调度：合批 —— 上面那一处在没有 rAF 时的兜底，0ms 一次
      window.setTimeout(run, 0);
    }
  }

  /**
   * 拿到某个组在栏里的容器（没有就建）。组头：⌄（收起 / 展开）· 名字（点一下改名）· 组员数 · 收着时汇总（等你 · 在跑）·
   * 悬停 / 焦点时右侧「⋯」（组的菜单；组头右键同一份）。点 ⌄ 或组头空白 ＝ 收起 / 展开。
   * **解散只去掉分组，一个 tab 都不动**（在「⋯」菜单里，撤得回）。改名 · 解散照组的账给的 `can`（不能 ⇒ 菜单项灰着说那一句，点名字不进改名）。
   * 隐藏组（`kind = hidden`）同一个组件，只换画法：名字前一颗「隐藏」图标；窄栏只剩图标 ＋ 计数，点开是一列组员的菜单。
   */
  private groupElFor(col: TabGroup, sids: readonly string[]): HTMLElement {
    let g = this.groupEls.get(col.id);
    if (!g) {
      const gid = col.id;
      const name = document.createElement("button");
      name.type = "button";
      name.className = "tab-group-name one-line";
      name.addEventListener("click", (e) => {
        // 不能改名 ⇒ 点名字同点组头空白（收展 · 窄栏开菜单）。
        if (!allowed(this.prefs.collections.find((c) => c.id === gid)?.can?.rename)) return;
        e.stopPropagation();
        this.beginGroupRename(gid, name);
      });
      const more = document.createElement("button");
      more.type = "button";
      more.className = "tab-group-more";
      more.setAttribute("aria-label", copyText("tabBar.group.more"));
      more.appendChild(icon("more", "compact"));
      more.addEventListener("click", (e) => {
        e.stopPropagation();
        this.openGroupMenu(gid, { el: more, align: "end" });
      });
      g = groupShell(name, [more]);
      const head = g.head;
      this.headGid.set(head, gid);
      // 拖整组刚松手的那次 click：不收展、不改名（捕获阶段先吞掉）。
      head.addEventListener(
        "click",
        (e) => {
          if (this.host.takeSuppressedHeadClick(gid)) e.stopPropagation();
        },
        true,
      );
      // 点 ⌄ 或组头空白（名字与「⋯」自己吞了 click）⇒ 收起 / 展开；窄栏下隐藏组的组头 ⇒ 组员开成一列菜单（列表不在栏里展开）。
      head.addEventListener("click", () => {
        if (folded() && isHiddenIn(this.prefs.collections, gid)) this.openMembersMenu(gid);
        else this.toggleGroup(gid);
      });
      head.addEventListener("contextmenu", (e) => {
        e.preventDefault();
        e.stopPropagation();
        this.openGroupMenu(gid, { x: e.clientX, y: e.clientY });
      });
      if (isHiddenIn(this.prefs.collections, gid)) {
        const glyph = document.createElement("span");
        glyph.className = "tab-hidden-icon";
        glyph.appendChild(icon("hidden", "compact"));
        head.insertBefore(glyph, g.name);
        g.wrap.classList.add("tab-hidden");
        attachTooltip(head, () => copyText("tabBar.hidden.tip"));
      }
      this.listEl.appendChild(g.wrap);
      this.groupEls.set(gid, g);
    }
    paintHead(g, col.name, sids, col.counts, col.collapsed === true, this.store.activeId);
    return g.list;
  }

  /** 窄栏：点隐藏组那一颗 ⇒ 组员开成一列菜单（每行：状态点 · 名字 · 状态一句；点一行切过去）。 */
  private openMembersMenu(gid: string): void {
    const g = this.groupEls.get(gid);
    const col = this.prefs.collections.find((c) => c.id === gid);
    if (!g || !col) return;
    const now = Date.now();
    const rows = this.rows();
    const at = rows.findIndex((r) => r.kind === "head" && r.gid === gid);
    const sids = at < 0 ? [] : rows.slice(at + 1, subtreeEnd(rows, at)).flatMap((r) => (r.kind === "tab" ? [r.sid] : []));
    const items: MenuItem[] = sids.map((sid) => {
      const t = this.store.tabs.get(sid)!;
      return {
        id: sid,
        label: t.title,
        avatar: statusDot(dotOf(t), stateWord(t), "compact"),
        detail: stateLine(t, now).text,
        detailTone: needsOf(t) ? "warn" : undefined,
        onClick: () => this.host.switchTo(sid),
      };
    });
    openMenu({ el: g.head, align: "start" }, items, { label: col.name });
  }

  /** 收起 / 展开一个组（落盘）。 */
  private toggleGroup(gid: string): void {
    const col = this.prefs.collections.find((c) => c.id === gid);
    if (!col) return;
    // 收起时焦点若在它子树里（组员 · 子组的组头与组员）⇒ 落到组头（那几行藏起来了）。
    const was = this.focusedRow();
    const rows = this.rows();
    const at = rows.findIndex((r) => r.kind === "head" && r.gid === gid);
    const inside = at < 0 ? [] : rows.slice(at + 1, subtreeEnd(rows, at));
    const under = was !== null && inside.some((r) => (r.kind === "tab" ? was.kind === "tab" && r.sid === was.sid : was.kind === "head" && r.gid === was.gid));
    void this.prefs.setCollapsed([gid], col.collapsed !== true);
    this.host.refreshTabBar();
    if (was !== null && ((was.kind === "head" && was.gid === gid) || under)) {
      if (was.kind === "head" || !this.focusRow(was)) this.focusRow({ kind: "head", gid });
    }
  }

  /** 组的菜单开在组头上（键盘：焦点在组头上按 Shift+F10 / 菜单键）。 */
  openGroupMenuAt(gid: string): void {
    const head = this.groupEls.get(gid)?.head;
    if (head) this.openGroupMenu(gid, { el: head, align: "end" });
  }

  /** 组的菜单（「⋯」/ 组头右键）：改名 · 收起或展开 · 全部收起 · 全部展开 · 在计划中查看本组接手的块（宿主挂了才有）· 关闭组里已结束的（n）· 解散分组。 */
  private openGroupMenu(gid: string, anchor: MenuAnchor): void {
    const col = this.prefs.collections.find((c) => c.id === gid);
    if (!col) return;
    const all = this.prefs.collections.map((c) => c.id);
    const ended = [...this.store.tabs.values()].filter((t) => t.group === gid && closesQuietly(t.face)).length;
    const nameEl = this.groupEls.get(gid)?.name;
    // 改名 · 解散照组的账给的那一格灰不灰（不判 id）。
    const rename = col.can?.rename;
    const dissolve = col.can?.dissolve;
    const items: MenuItem[] = [
      { label: copyText("rsFilewinWriteops.label.rename"), enabled: allowed(rename), why: whyNot(rename), onClick: () => nameEl && this.beginGroupRename(gid, nameEl) },
      { label: col.collapsed ? copyText("askBlock.fold.expand") : copyText("kit.dock.close"), onClick: () => this.toggleGroup(gid) },
      {
        label: copyText("tabMenu.group.collapseAll"),
        onClick: () => {
          void this.prefs.setCollapsed(all, true);
          this.host.refreshTabBar();
        },
      },
      {
        label: copyText("history.list.expandAll"),
        onClick: () => {
          void this.prefs.setCollapsed(all, false);
          this.host.refreshTabBar();
        },
      },
      { divider: true, label: "" },
      ...(this.host.planForGroup
        ? [
            {
              label: copyText("tabMenu.group.inPlan"),
              onClick: () =>
                this.host.planForGroup?.(
                  gid,
                  col.name,
                  [...this.store.tabs.values()].filter((t) => t.group === gid).map((t) => ({ origin: t.origin, sid: t.sessionId })),
                ),
            },
          ]
        : []),
      { label: copyText("sessionState.closeEnded.inGroup", { n: ended }), enabled: ended > 0, onClick: () => this.host.closeEndedIn(gid) },
      { divider: true, label: "" },
      ...this.nestItems(col),
      {
        label: copyText("tabMenu.group.dissolve"),
        enabled: allowed(dissolve),
        why: whyNot(dissolve),
        onClick: () => {
          // 撤得回 ⇒ 不确认：直接解散 ＋ 各台收下了才出 8 秒撤销（组员留在原位）；撤销照后端回包那几问，组回到同一个 id。
          const landed = this.prefs.dissolveGroup(gid);
          this.host.refreshTabBar();
          this.prefs.offerDissolveUndo(copyText("tabBar.group.dissolved", { name: col.name }), landed);
        },
      },
    ];
    openMenu(anchor, items, { label: col.name });
  }

  /**
   * 组的菜单里挪层那两项：「移进组 ▸」列此刻能嵌进的那几组（后端算好的 `into`，先序）·「移到顶层」（组的账带 `can.top` 才有）。
   * 能不能挪照组的账给的 `can.nest` · `can.top`（不能 ⇒ 灰着说那一句）；隐藏组没有这两项。交组的账，撤销照后端回包。
   */
  private nestItems(col: TabGroup): MenuItem[] {
    if (isHiddenKind(col)) return [];
    const nest = col.can?.nest;
    const targets = (col.into ?? []).flatMap((id) => {
      const to = this.prefs.collections.find((c) => c.id === id);
      return to && to.id !== col.parent ? [{ label: to.name, onClick: () => this.prefs.nest(col.id, to.id) }] : [];
    });
    const items: MenuItem[] = [];
    if (targets.length > 0) items.push({ label: copyText("tabMenu.group.nestInto"), enabled: allowed(nest), why: whyNot(nest), submenu: targets });
    const top = col.can?.top;
    if (top) items.push({ label: copyText("tabMenu.group.nestTop"), enabled: allowed(top), why: whyNot(top), onClick: () => this.prefs.nest(col.id, null) });
    return items.length > 0 ? [...items, { divider: true, label: "" }] : [];
  }

  /**
   * 组头就地改名 —— 名字那一格换成 `<input>`：Enter 提交 / Esc 取消 / blur 提交。
   *
   * - 名字按钮只藏不摘（`hidden`），输入框插在它后面 ⇒ 整刷那条「名字没变就不写」照旧写在按钮上，不碰输入框。
   * - Esc 只走 overlay 栈（输入框自己不认 Esc）：改名时 Esc 只取消改名，不连带关别的弹层；Enter · Esc · 失焦都进同一个只认一次的 `finish`。
   * - 提交值 `trim` 后为空 ⇒ 当取消；与现名相同 ⇒ 不写（`renameCollection` 本身也把空名当不改）。
   */
  private beginGroupRename(id: string, name: HTMLElement): void {
    const cur = this.prefs.collections.find((x) => x.id === id);
    if (name.hidden || !allowed(cur?.can?.rename)) return; // 已经在改 · 这一组不能改名
    const input = document.createElement("input");
    input.type = "text";
    input.className = rs.input;
    input.value = cur?.name ?? "";
    let done = false;
    const overlay: OverlayHandle = {
      handleEsc: () => {
        finish(false, true);
      },
    };
    const finish = (commit: boolean, viaKey = false): void => {
      if (done) return;
      done = true;
      dispatcher.popOverlay(overlay);
      const next = input.value.trim();
      // 按 Enter / Esc 收的框：焦点回到组头（键盘接着走）；失焦收的不抢焦点。
      const refocus = viaKey && document.activeElement === input;
      input.remove();
      name.hidden = false;
      if (refocus) this.groupEls.get(id)?.head.focus();
      if (!commit || !next) return;
      const now = this.prefs.collections.find((x) => x.id === id);
      if (!now || now.name === next) return;
      void this.prefs.renameGroup(id, next);
      this.host.refreshTabBar();
    };
    input.addEventListener("keydown", (ev) => {
      if (ev.key === "Enter" && !ev.isComposing) {
        ev.preventDefault();
        finish(true, true);
      }
    });
    input.addEventListener("blur", () => finish(true));
    name.hidden = true;
    name.after(input);
    dispatcher.pushOverlay(overlay);
    input.focus();
    input.select();
  }

  /** 账号快照换了 ⇒ 所有 tab 的账号徽章就地重刷。 */
  refreshAccountBadges(): void {
    for (const [sid, refs] of this.tabButtons) {
      const tab = this.store.tabs.get(sid);
      if (tab) this.updateAccountBadge(refs, sid, tab);
    }
  }

  /**
   * 账号头像：照会话那台写好的那一份（`session-account` 的 `badge`）：那台判了与默认号不同、号查得了才出；
   * 幽灵 ＝ 上次的号。悬停那一句也是那台写好的。这里不比、不判。
   */
  private updateAccountBadge(refs: TabButtonRefs, sid: string, tab: Tab): void {
    const hide = (): void => {
      if (refs.acctDrawn === "") return;
      refs.acctDrawn = "";
      refs.acctBadge.textContent = "";
      refs.acctBadge.className = "tab-acct-badge";
      refs.acctBadge.style.display = "none";
    };
    const read = this.accountOf(sid, tab);
    const badge = read?.badge ?? null;
    if (read === null || badge === null || read.account === null) return hide();
    const name = read.account;
    const drawn = `${name}\u0000${badge.ghost ? 1 : 0}\u0000${accountColorOf(name, tab.origin) ?? ""}\u0000${badge.title}`;
    if (refs.acctDrawn === drawn) return;
    refs.acctDrawn = drawn;
    refs.acctBadge.textContent = "";
    refs.acctBadge.className = "tab-acct-badge";
    refs.acctBadge.appendChild(accountAvatarEl(name, { size: 14, ghost: badge.ghost, origin: tab.origin }));
    refs.acctBadge.title = badge.title;
    refs.acctBadge.style.display = "";
  }

  /** 这个会话的号：它那台写好的那一份（还没问回来 ⇒ `null`）。 */
  private accountOf(sid: string, tab: Tab): SessionAccountReply | null {
    const e = appStore.sessionAccount.get().get(sid);
    return e !== undefined && e.origin === tab.origin ? e.read : null;
  }

  private createTabButton(sid: string): TabButtonRefs {
    // 按钮本身**一个监听器都不挂** —— 手势全在 `barEl` 上委托（见构造体）；悬停卡经 kit 挂在根上。
    const root = document.createElement("button");
    root.className = "tab";
    this.sidOf.set(root, sid);
    const span = (cls: string): HTMLSpanElement => {
      const e = document.createElement("span");
      e.className = cls;
      return e;
    };

    const dot = statusDot("running", copyText("backend.status.connected"), "compact");
    dot.classList.add("tab-dot");
    dot.removeAttribute("title"); // 悬停卡说状态；点上不挂原生提示
    const abbr = span("tab-abbr");
    const machine = tag("");
    machine.classList.add("tab-machine");
    machine.style.display = "none";
    const titleEl = span("tab-title one-line");
    const label = span("tab-label");
    titleEl.append(label);

    const trail = span("tab-trail");
    const needs = span("tab-needs-word");
    // 额度：被卡住的会话标题后红字 `✕ 5h`（与「等批准」同位）。默认藏着，updateTabButton 按会话的轮换格填。
    const badge = span("tab-badge");
    const acctBadge = span("tab-acct-badge");
    acctBadge.style.display = "none";
    // 图钉：纯展示、不可点（固定是右键菜单那一项的事）。可见性交给 `.pinned` 类。
    const pinBadge = span("tab-pin");
    pinBadge.appendChild(icon("pin", "compact"));
    pinBadge.title = copyText("tabBatch.why.pinned");
    const holdBadge = document.createElement("span");
    holdBadge.className = qs.tabHold;
    holdBadge.style.display = "none";
    holdBadge.textContent = copyText("rot.tab.hold");
    trail.append(needs, holdBadge, badge, acctBadge, pinBadge);

    // 行尾动作：悬停 / 焦点时盖在行尾（带同色底与渐隐），标题不挪位。
    const acts = span("tab-acts");
    // 行尾动作的悬停提示委托在列表上（`actHint`）；这里只给读屏名。
    const act = (cls: string, name: Parameters<typeof icon>[0], label: string): HTMLSpanElement => {
      const b = span(cls);
      b.setAttribute("role", "button");
      b.setAttribute("aria-label", label);
      b.appendChild(icon(name, "compact"));
      return b;
    };
    // ↗ 拉前 · ⋯ · ×：↗ 一直渲，做不了灰着（`updateTabButton` 照 `frontBlocked` 写）。
    const frontBtn = act("tab-focus", "front", copyText("terminal.head.front"));
    acts.appendChild(frontBtn);
    acts.appendChild(act("tab-more", "more", copyText("history.row.more")));
    acts.appendChild(act("tab-close", "close", copyText("launch.slot.close")));

    root.append(dot, abbr, machine, titleEl, trail, acts);

    return { root, dot, abbr, machine, label, needs, badge, acctBadge, holdBadge, pinBadge, frontBtn, drawn: null, acctDrawn: "" };
  }

  /**
   * 悬停卡：标题全名 · 机器 · 目录 · 状态句（点 ＋ 一句，在等你时琥珀）· peek 一句 · 账号 · 分叉自（那台写好的那一句）。
   * 卡里没有能点的东西；peek 拿不到就不出那一行。tab 已经没了 ⇒ 不出。
   */
  hoverCard(sid: string): HTMLElement | null {
    const tab = this.store.tabs.get(sid);
    if (!tab) return null;
    const now = Date.now();
    const card = document.createElement("div");
    card.className = "tab-hover";
    const line = (cls: string, text: string): HTMLDivElement => {
      const d = document.createElement("div");
      d.className = cls;
      d.textContent = text;
      return d;
    };
    // 窄栏看不见组名 ⇒ 组员的悬停卡首行带上（I8：收起后看不见的信息进提示）。
    const col = folded() && tab.group !== null ? this.prefs.collections.find((c) => c.id === tab.group) : undefined;
    card.appendChild(line("tab-hover-title", col ? copyText("tabBar.group.memberHint", { group: col.name, title: tab.title }) : tab.title));
    // 「机器 · 目录」那一句是会话那台照看的这一端对它的称呼写好的（会话事实 `whereLine`）。
    if (tab.whereLine) card.appendChild(line("tab-hover-row tab-hover-mono", tab.whereLine));
    const st = stateLine(tab, now);
    const state = document.createElement("div");
    state.className = st.needs ? "tab-hover-state tab-hover-need" : "tab-hover-state";
    const d = dotOf(tab);
    state.append(statusDot(d, stateWord(tab), "compact"), document.createTextNode(st.text));
    card.appendChild(state);
    const peek = peekLine(tab);
    if (peek) card.appendChild(line("tab-hover-peek", peek));
    // 隐藏的：后端那一句（为什么不占标签页）。
    if (tab.hidden) card.appendChild(line("tab-hover-row", tab.hidden.said));
    // 号 · 轮换换过号那一句（从哪个号换过来）都是会话那台写好的；停发那一句照那台的轮换。
    const acct = this.accountOf(sid, tab);
    if (acct?.accountLine) card.appendChild(line("tab-hover-row", acct.accountLine));
    if (acct?.fromLine) card.appendChild(line("tab-hover-row", acct.fromLine));
    const rot = appStore.sessionRotation.get().get(sid)?.read;
    const held = holdOf(rot);
    if (held !== null) card.appendChild(line("tab-hover-row", held));
    if (tab.forkedLine) card.appendChild(line("tab-hover-row", tab.forkedLine));
    return card;
  }

  private updateTabButton(refs: TabButtonRefs, sid: string, tab: Tab): void {
    // 先把**要画成什么样**整个算出来，与上次画出去的比 —— 一样就一个 DOM 都不写。
    const active = sid === this.store.activeId;
    // 多选里的样子（`.selected`）与「当前 tab」（`.active`）是两件事，两个类各画各的。
    const selected = this.host.isSelected(sid);
    // 类照那颗点：已结束（已结束 · 记录已不在）· 状态不明（那台看不见）· Claude 已退出（tmux 会话还在）。
    const dot = dotOf(tab);
    const ended = isEnded(tab.face);
    const unseen = dot === "unknown";
    const pinned = tab.pinned;
    // 机器那一枚照脸（后端收下别台的会话时盖；本机的脸不带），不按来路分。
    const machine = tab.face?.machine ?? null;
    const remote = machine !== null;
    const lightClass = lightOf(dot);
    const reconnectable = canReattach(tab.face);
    const n = needsOf(tab);
    const needsText = n ? n.text : "";
    const unread = tab.unreadSaid !== null && !active;
    // 未读只在有未读、又不在等你时出（等你 ＞ 未读）；字是后端写好的（含「99+」），照摆。
    const unreadText = unread && !n ? (tab.unreadSaid ?? "") : "";
    // 空闲、跑完你还没看 ⇒ 标题 600 字重（点开即恢复）。
    const unseenDone = unread && dot === "idle";
    const titleText = tab.title;
    const abbr = abbrOf(tab);

    const flags = [active, selected, ended, unseen, pinned, remote, reconnectable, unreadText !== "", unseenDone, n !== null]
      .map((b) => (b ? "1" : "0"))
      .join("");
    const held = holdOf(appStore.sessionRotation.get().get(sid)?.read) !== null;
    // 点的读屏名是状态词：同一颗点可以换词（状态不明 → 空闲都是空闲点），所以词也进比对串。
    const dotName = stateWord(tab);
    const drawn = [flags, lightClass, dot, dotName ?? "", titleText, unreadText, needsText, held ? "1" : "", abbr, machine ?? ""].join("\u0000");
    if (refs.drawn !== drawn) {
      refs.drawn = drawn;
      refs.root.classList.toggle("active", active);
      refs.root.classList.toggle("selected", selected);
      refs.root.classList.toggle("ended", ended);
      // 状态不明（那台看不见）：没有自己的样式（点 · 字都照脸画），只给判据与读屏读。
      refs.root.toggleAttribute("data-unseen", unseen);
      refs.root.classList.toggle("pinned", pinned);
      refs.root.toggleAttribute("data-remote", remote);
      // 状态钩子（没有样式、给判据与读屏读）：灯那一档 · 可重连。
      if (lightClass) refs.root.dataset.light = lightClass;
      else delete refs.root.dataset.light;
      refs.root.toggleAttribute("data-reconnectable", reconnectable);
      refs.root.classList.toggle("has-unread", unreadText !== "");
      refs.root.classList.toggle("unseen-done", unseenDone);
      refs.root.classList.toggle("waiting-you", n !== null);
      // 只写真变了的那几格（一个状态变了 ⇒ 这颗按钮上恰好：类 · 点的样子 · 点的读屏名）。
      paintDot(refs.dot, dot, dotName);
      if (refs.label.textContent !== titleText) refs.label.textContent = titleText;
      setText(refs.abbr, abbr);
      setShown(refs.machine, remote);
      if (machine !== null) setText(refs.machine, machine);
      setText(refs.needs, needsText);
      setShown(refs.needs, n !== null);
      setShown(refs.holdBadge, held);
      setText(refs.badge, unreadText);
    }
    this.updateAccountBadge(refs, sid, tab); // 账号头像随 tab 更新一并刷新
    // ↗ 灰不灰：照 `frontBlocked`（脸上 `can.front` 说不能 · 还没收到脸）；变了才写。
    const why = frontBlocked(tab.face);
    const was = refs.frontBtn.dataset.why ?? null;
    if (was !== why) {
      if (why === null) {
        delete refs.frontBtn.dataset.why;
        refs.frontBtn.removeAttribute("aria-disabled");
      } else {
        refs.frontBtn.dataset.why = why;
        refs.frontBtn.setAttribute("aria-disabled", "true");
      }
    }
  }
}

/** 字变了才写（整刷里一格没变就一个 DOM 都不写）。 */
function setText(el: HTMLElement, text: string): void {
  if (el.textContent !== text) el.textContent = text;
}

/** 显 / 藏：变了才写。 */
function setShown(el: HTMLElement, on: boolean): void {
  const want = on ? "" : "none";
  if (el.style.display !== want) el.style.display = want;
}

/** 行尾那几颗动作的悬停提示（按类认是哪一颗）。 */
function actHint(el: HTMLElement): string | null {
  if (el.classList.contains("tab-focus")) {
    const why = el.dataset.why;
    return why ? [copyText("terminal.head.front"), why].join(copyText("kit.text.sep")) : withKey(copyText("terminal.head.front"), "terminal.bring-front");
  }
  if (el.classList.contains("tab-close")) return withKey(copyText("launch.slot.close"), "tab.close-archived");
  if (el.classList.contains("tab-more")) return copyText("history.row.more");
  return null;
}

/** 悬停提示「名字 · 当前键位」（键位按 `config.json.keybindings` 现拼；没绑键只写名字）。 */
function withKey(name: string, action: Parameters<typeof dispatcher.effectiveChord>[0]): string {
  const chord = dispatcher.effectiveChord(action);
  return chord ? [name, KeybindingDispatcher.prettyChord(chord)].join(copyText("kit.text.sep")) : name;
}

/**
 * 组头那个组件的壳（普通组与隐藏组同一个）：⌄ · 名字 · 计数 · 收着时的汇总 · 窄栏那一颗点 · 空白 ·（各自的尾巴）＋ 组员列表。
 * 名字那一格由调用方建好交进来（点一下改名的按钮；不能改名的组点它同点组头）。
 */
function groupShell(name: HTMLElement, tail: HTMLElement[]): GroupEls {
  const wrap = document.createElement("div");
  wrap.className = "tab-group";
  const head = document.createElement("div");
  head.className = "tab-group-head";
  // 键盘走行时组头也是一行（↑↓ 能停在它上面）；不进 Tab 顺序。
  head.tabIndex = -1;
  const caret = document.createElement("button");
  caret.type = "button";
  caret.className = "tab-group-caret";
  caret.appendChild(foldCaret());
  name.classList.add("tab-group-name", "one-line");
  const count = document.createElement("span");
  count.className = "tab-group-count";
  const sum = document.createElement("span");
  sum.className = "tab-group-sum";
  const mini = document.createElement("span");
  mini.className = "tab-group-mini";
  const sp = document.createElement("span");
  sp.className = "tab-group-sp";
  head.append(caret, name, count, sum, mini, sp, ...tail);
  const list = document.createElement("div");
  list.className = "tab-group-list";
  wrap.append(head, list);
  return { wrap, head, list, caret, name, count, sum, mini, drawn: "" };
}

/**
 * 组头那几格：名字 · 栏里的组员数 · 收着 · 汇总（需手动 · 在跑 · 后台任务，后端 `groups-read` 数好的那几颗，字照组员那张脸）· 当前标签页在收着的里面。
 * 汇总只在收着时画。没变就不写。
 */
function paintHead(g: GroupEls, label: string, members: readonly string[], counts: readonly GroupCount[], collapsed: boolean, activeId: string | null): void {
  // 后端只出有的那几颗、序已排好（需手动 · 在跑 · 后台）。
  const shown = collapsed ? counts : [];
  const current = collapsed && activeId !== null && members.includes(activeId);
  const drawn = `${label}\u0000${members.length}\u0000${collapsed ? 1 : 0}\u0000${shown.map((c) => `${c.dot}:${c.text}:${c.word}`).join(",")}\u0000${current ? 1 : 0}`;
  if (g.drawn === drawn) return;
  g.drawn = drawn;
  if (g.name.textContent !== label) g.name.textContent = label;
  g.count.textContent = String(members.length);
  g.caret.setAttribute("aria-expanded", String(!collapsed));
  g.caret.setAttribute("aria-label", collapsed ? copyText("askBlock.fold.expand") : copyText("kit.dock.close"));
  g.wrap.classList.toggle("is-collapsed", collapsed);
  g.head.classList.toggle("is-current", current);
  g.wrap.classList.toggle("has-current", current);
  const chips = shown.map((c) => {
    const el = document.createElement("span");
    el.className = "tab-group-chip";
    el.dataset.dot = c.dot;
    el.append(statusDot(c.dot, c.word, "compact"), document.createTextNode(c.text));
    return el;
  });
  morph(g.sum, chips);
  // 窄栏只放得下一个点：后端排好的先后（需手动 ＞ 在跑 ＞ 后台）里的第一颗。
  const urgent = shown[0];
  morph(g.mini, urgent ? [statusDot(urgent.dot, urgent.word, "compact")] : []);
}
