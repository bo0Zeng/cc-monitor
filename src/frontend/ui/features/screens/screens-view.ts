/**
 * 主窗口顶层视图「屏幕」：左边每台一组（机器表的先后，本机在前），组里是那台 `screen-list` 答的屏；右边是选中那一块的一格
 * （`screen-cell.ts`）。浮层，Esc 经层栈退一层；关掉 ⇒ 那一格收（关流 ＝ 交回）。
 *
 * - 一台没答 ⇒ 那一组写那一句（后端写好的），上次那份照摆；没有屏 ⇒「没有开着的屏」；还没答 ⇒ 骨架。
 * - 什么时候再问：打开时 · 那台推 `changed {screens}`（不带体，重问那一台）· 机器表动了。开着不轮询；推送来的重画经 kit 的 `place`。
 * - 那一格点了［操作者会话］⇒ 关掉这一层，交 `goSession` 切到那条会话（切标签是 wiring 交进来的，屏这一块不认会话的件）。
 * - 选中的屏从名单里没了 ⇒ 那一格收、回到「选一块屏」。
 */
import { copyText } from "../../copy-table";
import { destLabel } from "../../global-dests";
import { machineName } from "../../ipc/chan-caller";
import type { Machine } from "../../ipc/origin";
import { dispatcher } from "../../keybindings/registry";
import { tag } from "../../kit/badge";
import { button } from "../../kit/button";
import { saidOf } from "../../kit/detail";
import { el } from "../../kit/el";
import { emptyState } from "../../kit/empty";
import { place } from "../../kit/morph";
import { skeletonRows } from "../../kit/skeleton";
import type { ScreenList } from "../../generated/screens/ScreenList";
import type { ScreenRow } from "../../generated/screens/ScreenRow";
import { ScreenCell } from "./screen-cell";
import type { ScreensReads } from "./screens-reads";
import s from "./screens.module.css";

/** 一台此刻的样子：答过的那一份（还没答 ⇒ `null`）· 上一问没答的那一句。 */
interface Group {
  list: ScreenList | null;
  down: string | null;
}

export class ScreensView {
  private readonly root: HTMLElement;
  private readonly listEl = el("div", s.slList);
  private readonly rightEl = el("div", s.slRight);
  private readonly pickEl: HTMLElement;
  private readonly cell: ScreenCell;
  private isOpen = false;
  private machines: Machine[];
  private readonly groups = new Map<Machine, Group>();
  private current: { origin: Machine; screen: string } | null = null;
  /** 每台问到第几问（叠着问只收最后一问）。 */
  private readonly seq = new Map<Machine, number>();

  constructor(
    private readonly reads: ScreensReads,
    machines: readonly Machine[],
    goSession: (origin: Machine, sid: string) => void,
  ) {
    this.machines = [...machines];
    this.cell = new ScreenCell(
      reads,
      () => this.paint(),
      (origin, sid) => {
        this.close();
        goSession(origin, sid);
      },
    );
    this.pickEl = emptyState({ text: copyText("screensView.cell.pick"), icon: "screen" });
    this.root = el("div", s.slView);
    const bar = el("div", s.slBar);
    bar.append(el("span", s.slTitle, destLabel("screens")), el("span", s.slSpacer), button({ label: copyText("mobKit.act.back"), kind: "ghost", onClick: () => this.close() }));
    const main = el("div", s.slMain);
    this.listEl.dataset.list = "";
    this.rightEl.append(this.pickEl);
    main.append(this.listEl, this.rightEl);
    this.root.append(bar, main);
  }

  get element(): HTMLElement {
    return this.root;
  }

  isVisible(): boolean {
    return this.isOpen;
  }

  handleEsc(): void {
    this.close();
  }

  open(): void {
    if (this.isOpen) return;
    this.isOpen = true;
    this.groups.clear();
    document.body.appendChild(this.root);
    dispatcher.pushOverlay(this);
    this.paint();
    for (const m of this.machines) void this.ask(m);
  }

  close(): void {
    if (!this.isOpen) return;
    this.isOpen = false;
    this.root.remove();
    dispatcher.popOverlay(this);
    this.select(null);
  }

  /** 机器表动了：照新的那一份排组，新来的那几台问一次。 */
  machinesMoved(now: readonly Machine[]): void {
    const added = now.filter((m) => !this.machines.includes(m));
    this.machines = [...now];
    for (const m of [...this.groups.keys()]) if (!now.includes(m)) this.groups.delete(m);
    if (this.current !== null && !now.includes(this.current.origin)) this.select(null);
    if (!this.isOpen) return;
    for (const m of added) void this.ask(m);
    this.paint();
  }

  /** 那台推来 `changed {screens}`（不带体）：重问那一台。 */
  changed(origin: Machine): void {
    if (!this.isOpen || !this.machines.includes(origin)) return;
    void this.ask(origin);
  }

  private async ask(origin: Machine): Promise<void> {
    const mine = (this.seq.get(origin) ?? 0) + 1;
    this.seq.set(origin, mine);
    try {
      const list = await this.reads.list(origin);
      if (this.seq.get(origin) !== mine || !this.isOpen) return;
      this.take(origin, list);
    } catch (e) {
      if (this.seq.get(origin) !== mine || !this.isOpen) return;
      this.groups.set(origin, { list: this.groups.get(origin)?.list ?? null, down: saidOf(e) });
      this.paint();
    }
  }

  private take(origin: Machine, list: ScreenList): void {
    // 还在路上的那一问答回来也不要了（这一份更新）。
    this.seq.set(origin, (this.seq.get(origin) ?? 0) + 1);
    this.groups.set(origin, { list, down: null });
    const cur = this.current;
    if (cur !== null && cur.origin === origin) {
      const row = list.screens.find((r) => r.screen === cur.screen);
      if (row === undefined) this.select(null);
      else this.cell.update(row);
    }
    this.paint();
  }

  private select(pick: { origin: Machine; row: ScreenRow } | null): void {
    if (pick === null) {
      this.current = null;
      this.cell.drop();
      this.rightEl.replaceChildren(this.pickEl);
    } else {
      this.current = { origin: pick.origin, screen: pick.row.screen };
      if (this.cell.element.parentElement !== this.rightEl) this.rightEl.replaceChildren(this.cell.element);
      this.cell.show(pick.origin, pick.row);
    }
    this.paint();
  }

  private paint(): void {
    if (!this.isOpen) return;
    const out: HTMLElement[] = [];
    for (const m of this.machines) {
      const g = this.groups.get(m);
      const head = el("div", s.slGroup, machineName(m));
      head.dataset.machine = m;
      out.push(head);
      if (g === undefined) {
        out.push(skeletonRows(3));
        continue;
      }
      if (g.down !== null) {
        const d = el("div", s.slDown, g.down);
        d.dataset.down = "";
        out.push(d);
      }
      const rows = g.list?.screens ?? [];
      if (g.list !== null && rows.length === 0) {
        const e = el("div", s.slNone, copyText("screensView.list.none"));
        e.dataset.none = "";
        out.push(e);
      }
      for (const r of rows) out.push(this.rowOf(m, r));
    }
    place(this.listEl, out);
  }

  private rowOf(origin: Machine, r: ScreenRow): HTMLElement {
    const row = el("button", s.slRow);
    row.type = "button";
    row.dataset.screen = r.screen;
    const cur = this.current;
    if (cur !== null && cur.origin === origin && cur.screen === r.screen) row.setAttribute("aria-current", "true");
    const name = el("span", s.slRowName, r.screen);
    const mine = this.cell.holds(origin, r.screen);
    if (mine || r.held) {
      const t = tag(mine ? copyText("screensView.list.heldMine") : copyText("screensView.list.heldElsewhere"));
      t.dataset.held = mine ? "mine" : "elsewhere";
      name.append(t);
    }
    row.append(name, el("span", s.slRowMeta, r.size));
    row.addEventListener("click", () => this.select({ origin, row: r }));
    return row;
  }
}
