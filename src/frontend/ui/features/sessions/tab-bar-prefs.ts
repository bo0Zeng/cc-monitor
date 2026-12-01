/**
 * tab 栏的分组 · 固定 · 先后。
 *
 * 组 · 固定 · 栏上的先后与集合都是后端的数据（`history/groups.rs` 合好、`face_core::bar::lay` 摆好的那一份 `bar`，随 `groups-read` 回来）。
 * 这里只照组的账（`group-book.ts`）读回来的那一份画：组表 · 栏上的行（[`rows`]）· 每个 tab 画在哪一组（`Tab.group`）· 固没固定（`Tab.pinned`），
 * 都照 `bar` 那一格赋值、不另判；`bar` 里有、这扇窗没开着的会话复活成灰标签。
 * 拖动 · 关掉 · 嵌套只交意图（`barMove` · `dismiss` · `nest`），交完不改内存：那台推 `changed {groups}`，账重读一次，读回来的就是真相。
 * 留在这台 `config.json` 的只有这扇窗自己的看法：收着的组 `tabBar.collapsed`（`tab-bar-state.ts`）。
 */
import {
  collapsedAtStart,
  getCollapsed,
  getLegacyHiddenOpen,
  setCollapsed as writeCollapsed,
  upgradeHiddenOpen,
} from "./tab-bar-state";
import { isHiddenKind, layRows, type Row } from "./tab-drop";
import type { Tab } from "./tab-model";
import { isEnded } from "./face-can";
import { copyText } from "../../copy-table";
import { failToast, undoToast } from "../../kit/toast";
import type { TabStore } from "./tab-store";
import type { Machine } from "../../ipc/origin";
import type { GroupBook } from "./group-book";
import type { BarRow as BarLine } from "../../generated/sessions/BarRow";
import type { BarTab } from "../../generated/sessions/BarTab";
import type { BarTo } from "../../generated/sessions/BarTo";
import type { BarWhat } from "../../generated/sessions/BarWhat";
import type { GroupCount } from "../../generated/sessions/GroupCount";
import type { GroupCan } from "../../generated/sessions/GroupCan";
import type { GroupKind } from "../../generated/sessions/GroupKind";
import type { HereGroup } from "../../generated/sessions/HereGroup";
import type { SessionsBatchReq } from "../../generated/files/SessionsBatchReq";

/** 栏里的一组：名字 · 组头那几颗点（后端数好的）· 哪一种 · 能做哪几样（后端给的）· 父组与能嵌进的那几组（后端算好的）· 收着（这扇窗的看法）。 */
export interface TabGroup {
  id: string;
  name: string;
  counts: GroupCount[];
  /** 哪一种（出口只照它换画法）；缺 ＝ `user`。 */
  kind?: GroupKind;
  /** 改名 · 解散 · 挪层此刻能不能做（灰不灰照它，不判 id）；缺 ＝ 都能。 */
  can?: GroupCan;
  /** 父组（顶层 ⇒ 缺）。 */
  parent?: string;
  /** 此刻能嵌进去的那几组（照先序；后端去掉了自己的子树与会超深的）。 */
  into?: string[];
  /** 收着（组员不显示，组头汇总需手动 / 在跑）；展开 ⇒ 不写这一格。 */
  collapsed?: true;
}

/** 落盘偏好要宿主做的那几件。 */
export interface TabBarPrefsHost {
  refreshTabBar(): void;
  /** 复活 `bar` 里有、这扇窗没开着的会话用（与活跃清单一到就建的骨架 tab 是同一条路）。 */
  createSkeletonTab(
    sessionId: string,
    projectDir: string | null,
    origin: Machine,
    background: boolean,
  ): void;
  /** 复活出来的固定 tab 空态里那颗「Resume 这个会话」（与右键菜单的 Resume 同一个动作）。 */
  resumeTab(sessionId: string): Promise<void>;
  /** 这个会话的流容器（那颗提示挂在里面；流容器是流视图那一半的，没有这个 tab ⇒ `null`）。 */
  streamElOf(sessionId: string): HTMLElement | null;
}

/** 一条会话在账上的键（同一个 sid 在两台上是两条）。 */
function keyOf(origin: Machine, sid: string): string {
  return `${origin}\n${sid}`;
}

export class TabBarPrefs {
  /** 组表：照组的账读回来的那一份（先序；隐藏组恒在最后）。谁画在哪一组看 `Tab.group`。 */
  collections: TabGroup[] = [];
  /** 读到过一份组的账没有。撕离出来的查看窗不接账 ⇒ 恒 `false` ⇒ 不给分组入口。 */
  collectionsLoaded = false;
  /** 读到过一份组的账没有（固定那一半同一份账；没读到 ⇒ 不给固定入口）。 */
  pinnedLoaded = false;
  /** 最近一份账里的会话栏（`face_core::bar::lay` 摆好的平铺的行）；还没读到 ⇒ `null`。 */
  private bar: BarLine[] | null = null;
  /** 最近一份 `bar` 里的标签：会话 ⇒ 那一行。 */
  private onBar = new Map<string, BarTab>();
  /** 收着的组（`tabBar.collapsed`：这扇窗的看法，不进后端）。 */
  private collapsed = new Set<string>();
  /**
   * 盘上那两格（`collapsed` · 旧键 `hiddenOpen`）读到了、还没照隐藏组定过起来时收哪几组 ⇒ 那两格；定过了 ⇒ `"settled"`；还没读 ⇒ `null`。
   * 隐藏组的 id 要等组的账，两样都到了那一刻定一次（[`settleCollapsed`]）。
   */
  private disk: { collapsed: string[] | null; legacyOpen: boolean | undefined } | "settled" | null = null;
  /** 组的账（主窗口接上；没接 ⇒ 只画、不写）。 */
  private book: GroupBook | null = null;
  /** 每组的整份记录（id · 名字 · 时刻）：只有一条「新建分组」进组时随 `move` 抄进组员那一台。 */
  private records = new Map<string, HereGroup>();
  /** 撤销期里从栏上摘下来的（sid）：`bar` 里还列着也不复活；只由宿主摘 · 放回（[`setGone`]），推送不清。 */
  private readonly detached = new Set<string>();
  /** 「关掉」那一句交出去了的（键：台 ＋ sid）：推回来的 `bar` 里不再列它之前不复活。 */
  private readonly dismissed = new Set<string>();
  /** 等那一组画出来再做的（新起的组打开名字框）：组 id ⇒ 那几件。 */
  private readonly drawn = new Map<string, Array<() => void>>();
  /**
   * 复活出来的固定 tab 的空态提示（sid → 元素）。复活的 tab 里一条内容都没有（已结束的会话只能 resume），
   * 不放点东西进去，点它就是一片空白、与坏了没有区别。复活成活的（真 resume 上了）时摘掉。
   */
  private readonly pinHintEls = new Map<string, HTMLElement>();

  constructor(
    private readonly store: TabStore,
    private readonly host: TabBarPrefsHost,
  ) {}

  /** 接上组的账：每读回来一份就照它重画。 */
  attachBook(book: GroupBook): void {
    this.book = book;
    book.subscribe(() => this.applyRead());
    this.applyRead();
  }

  /** 拉一次这扇窗自己的看法（收着的组）并重画（宿主启动时调一次）。 */
  async loadCollections(): Promise<void> {
    const [collapsed, legacyOpen] = await Promise.all([getCollapsed(), getLegacyHiddenOpen()]);
    this.collapsed = new Set(collapsed ?? []);
    this.disk = { collapsed, legacyOpen };
    this.settleCollapsed();
    this.collections = this.collections.map((c) => this.withCollapsed(c));
    this.host.refreshTabBar();
  }

  /** 盘上那两格到了、组的账里也认出了隐藏组 ⇒ 照 `collapsedAtStart` 定一次起来时收哪几组；要换掉旧键就写回一次（5.4.0 删写回那一支）。 */
  private settleCollapsed(): void {
    const hid = this.hiddenGroup()?.id;
    if (this.disk === null || this.disk === "settled" || hid === undefined) return;
    const at = collapsedAtStart(this.disk.collapsed, this.disk.legacyOpen, hid);
    this.disk = "settled";
    this.collapsed = new Set(at.collapsed);
    if (at.upgrade && this.collectionsLoaded) void upgradeHiddenOpen(at.collapsed).catch((e: unknown) => console.warn("[tab-bar] 旧键换进 collapsed 没写成：", e));
  }

  private withCollapsed(c: TabGroup): TabGroup {
    const { collapsed: _was, ...rest } = c;
    return this.collapsed.has(c.id) ? { ...rest, collapsed: true } : rest;
  }

  /** 组的账里隐藏组那一份记录（进 · 出隐藏组交它）；组的账还没到 ⇒ `null`。 */
  hiddenGroup(): HereGroup | null {
    const c = this.collections.find(isHiddenKind);
    return c ? (this.records.get(c.id) ?? null) : null;
  }

  /** 「移到组 ▸」列的那几组：隐藏组不在里面（右键顶层的「隐藏」就是移进隐藏组）。 */
  joinable(): TabGroup[] {
    return this.collections.filter((c) => !isHiddenKind(c));
  }

  /**
   * 栏上从上到下的行（`tab-drop.ts::layRows`）：照最近一份 `bar`；`bar` 里还没有、这扇窗开着的活标签排顶层最后。
   * 还没读到过 `bar` ⇒ 这扇窗开着的（隐藏的不画：不知道隐藏组）照开的先后。
   */
  rows(): Row[] {
    const extra = this.store.orderedIds.flatMap((sid) => {
      const t = this.store.tabs.get(sid);
      if (!t || this.onBar.has(keyOf(t.origin, sid))) return [];
      if (this.bar === null ? t.hidden != null : !this.offBarShown(t)) return [];
      return [{ sid, origin: t.origin }];
    });
    const folded = new Set(this.collections.filter((c) => c.collapsed).map((c) => c.id));
    const hid = this.collections.find(isHiddenKind)?.id ?? null;
    return layRows(this.bar, (sid) => this.store.tabs.has(sid), extra, folded, hid);
  }

  /** `bar` 里没有的这一条画不画：活着的（刚起、等下一份 `bar`）· 当前这一个画；已结束的那台判它不在栏上 ⇒ 不画。 */
  private offBarShown(t: Tab): boolean {
    return t.sessionId === this.store.activeId || !isEnded(t.face);
  }

  /** 照账上最近那一份重画：组表 · 栏 · 每个 tab 的组与固定 · `bar` 里有、这扇窗没开着的复活成灰标签。 */
  private applyRead(): void {
    const read = this.book?.read();
    if (!read) return;
    this.collections = read.groups.map((g) => ({
      id: g.id,
      name: g.title,
      counts: g.counts,
      kind: g.kind,
      can: g.can,
      into: g.into,
      ...(g.parent !== undefined ? { parent: g.parent } : {}),
    }));
    for (const g of read.groups) {
      if (g.name !== null) this.records.set(g.id, { id: g.id, name: g.name, made: g.made ?? 0, named: g.named ?? 0 });
    }
    this.collectionsLoaded = true;
    this.settleCollapsed();
    this.collections = this.collections.map((c) => this.withCollapsed(c));
    this.bar = read.bar;
    this.onBar = new Map(read.bar.flatMap((r) => (r.is === "tab" ? [[keyOf(r.origin, r.sid), r] as [string, BarTab]] : [])));
    // 推回来的那一份里已不列着的 ⇒ 关掉那一句落地了，不再挡复活。
    for (const k of [...this.dismissed]) if (!this.onBar.has(k)) this.dismissed.delete(k);
    for (const t of this.store.tabs.values()) this.stamp(t);
    for (const b of this.onBar.values()) this.revive(b);
    this.pinnedLoaded = true;
    this.host.refreshTabBar();
    for (const [gid, fns] of [...this.drawn]) {
      if (!this.isDrawn(gid)) continue;
      this.drawn.delete(gid);
      for (const fn of fns) fn();
    }
  }

  /** 一个 tab 画在哪一组 · 固没固定：照最近一份 `bar` 那一格（不在 `bar` 里 ⇒ 顶层、不固定）。账还没到 ⇒ 不动。 */
  stamp(tab: Tab): void {
    if (this.bar === null) return;
    const b = this.onBar.get(keyOf(tab.origin, tab.sessionId));
    tab.group = b?.group ?? null;
    tab.pinned = b?.pinned ?? false;
  }

  /** `bar` 里有、这扇窗没开着（也不是刚关掉的）：照那台给的那几格造灰标签。 */
  private revive(b: BarTab): void {
    if (this.store.tabs.has(b.sid) || this.detached.has(b.sid) || this.dismissed.has(keyOf(b.origin, b.sid))) return;
    this.host.createSkeletonTab(b.sid, b.facts.cwd, b.origin, b.facts.bg);
    const t = this.store.tabs.get(b.sid);
    if (!t) return;
    t.parentPath = b.facts.record ?? ""; // resume 与「有没有记录」都靠它
    t.title = b.facts.title; // 骨架期就显示正确标题，不等读文件
    t.group = b.group ?? null;
    t.pinned = b.pinned;
    this.mountPinHint(t);
  }

  /** `sid` 所在的组（`null` = 顶层 / 没这个 tab）。 */
  groupAt(sid: string): TabGroup | null {
    const gid = this.store.tabs.get(sid)?.group ?? null;
    return gid === null ? null : (this.collections.find((c) => c.id === gid) ?? null);
  }

  /** 那一组在栏上有组头了：组表里有它、这一份栏摆得出它的组头（组里有这扇窗开着的）。 */
  private isDrawn(gid: string): boolean {
    return this.collections.some((c) => c.id === gid) && this.rows().some((r) => r.kind === "head" && r.gid === gid);
  }

  /** 那一组画出来了（组表里有它）再做 `fn`：此刻已在 ⇒ 当场做。 */
  whenDrawn(gid: string, fn: () => void): void {
    if (this.isDrawn(gid)) {
      fn();
      return;
    }
    this.drawn.set(gid, [...(this.drawn.get(gid) ?? []), fn]);
  }

  /**
   * 栏上拖动（拖放 · 键盘挪位 · 菜单进出组）：经组的账交 `{what, to}`，不改内存。回起的新组 id（没起 · 没交成 ⇒ `null`）。
   * 没送到的台 · 拖不成 ⇒ 「分组没交成」那一条（账重读一次）。没接账 ⇒ 不交。
   */
  barMove(what: BarWhat, to: BarTo): Promise<string | null> {
    if (!this.book) return Promise.resolve(null);
    return this.book.barMove(what, to).then(
      (made) => made?.id ?? null,
      (e: unknown) => {
        this.failed(e);
        return null;
      },
    );
  }

  /**
   * 只一条的「新建分组」：组的账给它起一个组（名字后端照它起：它的目录名），再把它交进去。回新组的 id（没成 ⇒ `null`）。
   */
  foundOne(sid: string): Promise<string | null> {
    const t = this.store.tabs.get(sid);
    const book = this.book;
    if (!t || !book) return Promise.resolve(null);
    return book
      .makeFor([{ machine: t.origin, sid }])
      .then(async (rec) => {
        this.records.set(rec.id, rec);
        // 原来在别的组里 ⇒ 同一问出那一组（不然一条在两组，栏上只画在先建的那一组）。
        await book.move(t.origin, sid, rec, t.group);
        return rec.id;
      })
      .catch((e: unknown) => {
        this.failed(e);
        return null;
      });
  }

  /**
   * 组头「移进 ▸ 某组」·「移到顶层」（`into` ＝ `null`）：交组的账，各片写成了 ⇒ 可撤的 toast（撤销照后端给的那几问嵌回原处）。
   */
  nest(gid: string, into: string | null): void {
    const book = this.book;
    const col = this.collections.find((c) => c.id === gid);
    if (!book || !col) return;
    void book.nest(gid, into).then(
      (back) => {
        if (back.length > 0) undoToast(copyText("tabBar.group.moved", { name: col.name }), () => void book.regroup(back).catch((e: unknown) => this.failed(e)), () => {});
      },
      (e: unknown) => this.failed(e),
    );
  }

  /**
   * 组头 ×：解散。只去掉分组，一个 tab 都不动（集合是视图，不是容器）：交本机，它发给有这组的每一片，各片摘掉那一组。
   * 回撤销那几问（后端分好的：用各片原来的记录进回去，同一个 id）；没交成 · 没接账 ⇒ `null`。
   */
  dissolveGroup(gid: string): Promise<SessionsBatchReq[] | null> {
    if (!this.book) return Promise.resolve(null);
    return this.book.dissolve(gid).then(
      (undo) => undo,
      (e: unknown) => {
        this.failed(e);
        return null;
      },
    );
  }

  /**
   * 解散交成了、有撤销那几问 ⇒ 可撤的 toast（`title`）：撤销把那几问原样交回本机（组回到同一个 id），账重读一次。
   * 有没送到的那几台 ⇒ 不给撤销（已说过没成那一句）：那几台记着欠一句解散，那台再答时会补发，放回去也会再被摘掉。
   */
  offerDissolveUndo(title: string, landed: Promise<SessionsBatchReq[] | null>): void {
    void landed.then((undo) => {
      const book = this.book;
      if (!book || !undo || undo.length === 0) return;
      undoToast(title, () => void book.replay(undo).catch((e: unknown) => this.failed(e)), () => {});
    });
  }

  /** 收起 / 展开这几个组（这扇窗的看法 `tabBar.collapsed`，落盘）。都已是那个样子 ⇒ 零写。 */
  setCollapsed(gids: readonly string[], on: boolean): Promise<void> {
    let changed = false;
    for (const gid of gids) {
      if (this.collapsed.has(gid) === on) continue;
      changed = true;
      if (on) this.collapsed.add(gid);
      else this.collapsed.delete(gid);
    }
    if (!changed) return Promise.resolve();
    // 起来时那一次还没定（组的账没到）⇒ 用户这一下就是盘上的新那一份，定的时候照它。
    if (this.disk !== null && this.disk !== "settled") this.disk = { ...this.disk, collapsed: [...this.collapsed] };
    this.collections = this.collections.map((c) => this.withCollapsed(c));
    return this.persistCollapsed();
  }

  private persistCollapsed(): Promise<void> {
    return writeCollapsed([...this.collapsed]).catch((e: unknown) => this.failed(e));
  }

  /**
   * 要切到的标签页在收着的组里（Ctrl+J · 命令面板 · 通知；隐藏组同样；套着的几层一路往上）⇒ 那几组展开（不再自动收回）。
   * 回有没有展开。
   */
  expandFor(sid: string): boolean {
    const shut: string[] = [];
    for (let col = this.groupAt(sid); col !== null; col = col.parent === undefined ? null : (this.collections.find((c) => c.id === col!.parent) ?? null)) {
      if (col.collapsed) shut.push(col.id);
    }
    if (shut.length === 0) return false;
    void this.setCollapsed(shut, false);
    return true;
  }

  /** 组头就地改名（交本机，它发给有这组的每一片）。空名 / 与现名相同 ⇒ 零写。 */
  renameGroup(gid: string, name: string): Promise<void> {
    const n = name.trim();
    const g = this.collections.find((c) => c.id === gid);
    if (!g || !n || g.name === n) return Promise.resolve();
    this.collections = this.collections.map((c) => (c.id === gid ? { ...c, name: n } : c));
    const rec = this.records.get(gid);
    if (rec) this.records.set(gid, { ...rec, name: n });
    if (!this.book) return Promise.resolve();
    return this.book.rename(gid, n).catch((e: unknown) => this.failed(e));
  }

  /** 固定 · 取消固定：会话那台一条注解。回「那台收下了没有」（没收下 ⇒ 已说过、账重读）。 */
  private pin(origin: Machine, sid: string, on: boolean): Promise<boolean> {
    if (!this.book) return Promise.resolve(true);
    return this.book.pin(origin, sid, on).then(
      () => true,
      (e: unknown) => {
        this.failed(e, copyText("tabBar.persist.pinnedFailed"));
        return false;
      },
    );
  }

  /** 分组 · 固定 · 拖动没交成：toast ＋ 记日志；账重读一次（栏回到真相）。 */
  private failed(e: unknown, title: string = copyText("tabBar.persist.collectionsFailed")): void {
    console.warn("[tab-bar] 分组 / 固定 / 拖动没交成：", e);
    failToast(title, e);
    if (this.book) void this.book.again();
  }

  // ===== 固定（pinned）=====

  /** 复活出来的 tab 的空态：说清它是什么（固定的 · 栏上留着的已结束会话各一句）＋ 给出唯一的出口（resume）；没有留下记录的那种说「没有记录」。 */
  mountPinHint(tab: Tab): void {
    const sid = tab.sessionId;
    const degraded = this.pinIsDegraded(sid);
    const box = document.createElement("div");
    box.className = "pin-revived-hint";
    const head = document.createElement("strong");
    // 说到会话状态的字住文案表 `sessionState.*`（与 tab 的状态名同一处）。
    head.textContent = degraded
      ? copyText("sessionState.pinnedEmpty.head")
      : tab.pinned
        ? copyText("sessionState.pinned.head")
        : copyText("sessionState.revived.head");
    const body = document.createElement("p");
    body.textContent = degraded
      ? copyText("sessionState.pinnedEmpty.body")
      : tab.pinned
        ? copyText("sessionState.pinned.body")
        : copyText("sessionState.revived.body");
    box.append(head, body);
    if (!degraded) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "pin-revived-hint-btn";
      btn.textContent = copyText("history.row.resume");
      // 与右键菜单的「Resume」同一个动作，入口放在用户正看着的地方。
      btn.addEventListener("click", () => void this.host.resumeTab(sid));
      box.appendChild(btn);
    }
    this.host.streamElOf(sid)?.appendChild(box);
    this.pinHintEls.set(sid, box);
  }

  /** 复活成 live（resume 真的接上了）或 tab 关掉时，摘掉那块空态提示。 */
  clearPinHint(sid: string): void {
    this.pinHintEls.get(sid)?.remove();
    this.pinHintEls.delete(sid);
  }

  /** 右键菜单那一项：翻转固定，先改内存再交会话那台。不自动固定，这是唯一的入口。回「那台收下了没有」（没翻 ⇒ `false`）。 */
  togglePin(sid: string): Promise<boolean> {
    const tab = this.store.tabs.get(sid);
    if (!tab || !this.pinnedLoaded) return Promise.resolve(false);
    return this.setPinnedMany([sid], !tab.pinned);
  }

  /** 右键「固定 / 取消固定」· 撤销时放回：每一个翻到 `on`，各交会话那台一条注解。回「交了的都收下了」（一个都没交 ⇒ `false`）。 */
  setPinnedMany(sids: readonly string[], on: boolean): Promise<boolean> {
    if (!this.pinnedLoaded) return Promise.resolve(false);
    const work: Array<Promise<boolean>> = [];
    for (const sid of sids) {
      const tab = this.store.tabs.get(sid);
      if (!tab || tab.pinned === on) continue;
      tab.pinned = on;
      work.push(this.pin(tab.origin, sid, on));
    }
    if (work.length > 0) this.host.refreshTabBar();
    return Promise.all(work).then((oks) => oks.length > 0 && oks.every(Boolean));
  }

  /** 批量固定 · 取消固定交回来之后（本机后端合各台，`sessions-batch`）：那台收下了的那几个翻到 `on`（照回包挑格、不先翻），那几台的账各重读一次。 */
  landPinned(sids: readonly string[], on: boolean): void {
    let moved = false;
    for (const sid of sids) {
      const tab = this.store.tabs.get(sid);
      if (!tab) continue;
      this.book?.poke();
      if (tab.pinned === on) continue;
      tab.pinned = on;
      moved = true;
    }
    if (moved) this.host.refreshTabBar();
  }

  /** 撤销期里从栏上摘下来的（`on`）· 撤销放回去的 · 关掉做完的：摘着的那一段 `bar` 里还列着也不复活。 */
  setGone(tab: Tab, on: boolean): void {
    if (on) this.detached.add(tab.sessionId);
    else this.detached.delete(tab.sessionId);
  }

  /**
   * 点 × 关掉一个 tab、撤销期过了（它已不在栏上）：交组的账 `dismiss`（那台记关掉那一刻 · 取消固定 · 摘 rank）。
   * 推回来的 `bar` 里不再列它之前，不复活。会话自己结束不走这里。
   */
  forgetClosed(tab: Tab): void {
    this.detached.delete(tab.sessionId);
    this.dismissed.add(keyOf(tab.origin, tab.sessionId));
    if (!this.book) return;
    void this.book.dismiss([{ machine: tab.origin, sid: tab.sessionId }]).catch((e: unknown) => this.failed(e));
  }

  /**
   * 这个复活出来的固定 tab 点进去也没有东西可看：那台给的那几格里没有记录（记录已不在），
   * 且到现在也没有行回填过 `parentPath`。点它时要说人话。
   */
  private pinIsDegraded(sid: string): boolean {
    const row = [...this.onBar.values()].find((p) => p.sid === sid);
    if (!row || row.facts.record !== null) return false;
    return (this.store.tabs.get(sid)?.parentPath ?? "") === "";
  }
}
