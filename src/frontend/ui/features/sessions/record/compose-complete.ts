/**
 * **输入框打 `/` 那张补全列表**（电脑端；浮在输入那一行上方、盖住排队那一行，不挤版面）。
 *
 * 判法全在后端 `compose-hint`（这段字出不出列表 · 哪几行 · 什么顺序 · 打中哪一段 · 选中填什么 · Enter 做什么），手机问同一条；
 * 这里只画、只转发按键：每打一个字（组字结束之后）· 光标挪了就问一次本机后端（出不出列表照回包的 `open`；列表还没开着的那一问带 `fresh`，
 * 在补全样子里时那台的命令表重拉一次，之后每个字只用本机后端手上那一份）。只认最后那一问的回包。
 * 开着时压一层（只在焦点在输入框那一块里时收 Esc）：Esc 收列表、字留着，再按一下才离开输入框。
 * ↑↓ 选（默认选中第一行）· Tab 填 · Enter 照那一行的 `enter` 交回输入框（填 · 填了就发 · 先确认再发）· 点一行 ＝ Tab。
 */
import { budgetWithin, callTyped } from "../../../ipc/chan-caller";
import { LOCAL, type Machine } from "../../../ipc/origin";
import { saidOf } from "../../../kit/detail";
import { el } from "../../../kit/el";
import { dispatcher, type OverlayHandle } from "../../../keybindings/registry";
import type { ComposeHint } from "../../../generated/sessions/ComposeHint";
import type { ComposeRow } from "../../../generated/sessions/ComposeRow";
import s from "./composer.module.css";

/** 问本机后端这一次的成品（`machine` ＝ 会话所在那台）。 */
export type HintFn = (machine: Machine, sid: string, text: string, cursor: number, fresh: boolean) => Promise<ComposeHint>;

/** 一问的期限：本机进程往返是毫秒级；列表刚打开那一问要拉那台的命令表（跨台），给到同读那一档。 */
const HINT_BUDGET_MS = 30_000;

export const CHANNEL_HINT: HintFn = (machine, sid, text, cursor, fresh) =>
  callTyped(LOCAL, "compose-hint", { machine, sid, text, cursor, fresh }, budgetWithin(HINT_BUDGET_MS));

/** 选中一行交回输入框：按 Tab（点一行同它）· 按 Enter。 */
export type Pick = (row: ComposeRow, by: "tab" | "enter") => void;

export class ComposeComplete {
  /** 列表本身（开着时挂在输入那一行里，绝对定位在它上方）。 */
  readonly el: HTMLElement;
  private hint: ComposeHint | null = null;
  private sel = 0;
  private shown = false;
  /** 问了几次（只认最后那一问）。 */
  private asked = 0;
  private readonly layer: OverlayHandle;

  constructor(
    private readonly box: HTMLTextAreaElement,
    /** 开着时列表挂在哪（输入那一行，列表绝对定位在它上方）；收起 ⇒ 摘下。 */
    private readonly anchor: HTMLElement,
    within: HTMLElement,
    private readonly target: () => { origin: Machine; sid: string } | null,
    private readonly pick: Pick,
    private readonly ask: HintFn = CHANNEL_HINT,
  ) {
    this.el = el("div", s.composerHint);
    this.el.setAttribute("role", "listbox");
    this.el.dataset.role = "compose-hint";
    // 点一行不抢输入框的焦点。
    this.el.addEventListener("mousedown", (ev) => ev.preventDefault());
    this.layer = { within, passes: "all", handleEsc: () => this.close() };
  }

  /** 列表此刻开着。 */
  get open(): boolean {
    return this.shown;
  }

  /** 字变了 · 光标挪了：问一次（组字中不问，组字结束那一下宿主再叫）。 */
  async update(): Promise<void> {
    const t = this.target();
    if (t === null) {
      if (this.shown) this.close();
      return;
    }
    const text = this.box.value;
    const ask = ++this.asked;
    // 出不出列表全照回包的 `open`（这里不判）；列表开着时那一问才用缓存，没开着的那一问带 `fresh`（不在补全样子里的字后端当场答收起、不拉）。
    const fresh = !this.shown;
    let hint: ComposeHint;
    try {
      hint = await this.ask(t.origin, t.sid, text, this.box.selectionStart, fresh);
    } catch (e) {
      // 列表开着时才说问不成（没开着的那一问多半只是普通打字）。
      if (ask === this.asked && this.shown) this.show(null, saidOf(e));
      return;
    }
    if (ask !== this.asked) return;
    if (!hint.open) {
      if (this.shown) this.close();
      return;
    }
    const kept = this.hint?.rows[this.sel]?.name;
    this.sel = Math.max(0, hint.rows.findIndex((r) => r.name === kept));
    this.show(hint, hint.said);
  }

  /** 列表开着时的一键：↑↓ · Tab · Enter 归列表（认了 ⇒ `true`，已挡掉默认动作）。 */
  key(ev: KeyboardEvent): boolean {
    if (!this.shown || ev.shiftKey || ev.ctrlKey || ev.altKey || ev.metaKey) return false;
    const rows = this.hint?.rows ?? [];
    if (ev.key === "ArrowUp" || ev.key === "ArrowDown") {
      if (rows.length > 0) {
        this.sel = (this.sel + (ev.key === "ArrowUp" ? rows.length - 1 : 1)) % rows.length;
        this.paint(this.hint?.said ?? null);
      }
      ev.preventDefault();
      return true;
    }
    if (ev.key !== "Tab" && ev.key !== "Enter") return false;
    const row = rows[this.sel];
    // 还没有行（读取中 · 没有匹配）：Tab 不跳走焦点；Enter 照常归输入框。
    if (row === undefined) {
      if (ev.key === "Tab") ev.preventDefault();
      return ev.key === "Tab";
    }
    ev.preventDefault();
    this.close();
    this.pick(row, ev.key === "Tab" ? "tab" : "enter");
    return true;
  }

  /** 收起（字留着）。 */
  close(): void {
    this.asked++;
    this.shown = false;
    this.hint = null;
    this.sel = 0;
    this.el.remove();
    this.el.replaceChildren();
    dispatcher.popOverlay(this.layer);
  }

  private show(hint: ComposeHint | null, said: string | null): void {
    this.hint = hint;
    if (!this.shown) {
      this.shown = true;
      dispatcher.pushOverlay(this.layer);
      this.anchor.prepend(this.el);
    }
    this.paint(said);
  }

  private paint(said: string | null): void {
    const rows = (this.hint?.rows ?? []).map((r, i) => this.row(r, i === this.sel));
    if (said !== null && rows.length === 0) rows.push(el("div", s.composerHintSaid, said));
    this.el.replaceChildren(...rows);
    this.el.querySelector<HTMLElement>('[aria-selected="true"]')?.scrollIntoView?.({ block: "nearest" });
  }

  private row(r: ComposeRow, selected: boolean): HTMLElement {
    const line = el("div", s.composerHintRow);
    line.setAttribute("role", "option");
    line.setAttribute("aria-selected", String(selected));
    line.dataset.role = "compose-hint-row";
    const name = el("span", s.composerHintName, "/");
    if (r.hit === null) name.append(r.name);
    else {
      const [from, to] = r.hit;
      name.append(r.name.slice(0, from), el("span", s.composerHintHit, r.name.slice(from, to)), r.name.slice(to));
    }
    line.append(name);
    if (r.text !== null) line.append(el("span", s.composerHintText, r.text));
    for (const m of r.marks) line.append(el("span", s.composerHintMark, m));
    line.addEventListener("click", () => {
      this.close();
      this.pick(r, "tab");
    });
    return line;
  }
}
