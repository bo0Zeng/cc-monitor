/**
 * **编辑已发的一句**（桌面）：标签页里人说的那一句悬停出「编辑」，气泡就地变编辑框、原文填好，它后面的卡淡掉（示意从这里往后会退掉）。
 *
 * - 改动全攒在这一端：编辑 · 改字 · 选怎么退都不碰会话；改字落本地草稿（按那台 ＋ 会话 ＋ 那一句，重开还在）。
 * - 开框那一下就问会话那台 `session-rewind-options`（带那一句），退法就地摆在字下面：「怎么退」那几项（缺省那一项先选上；不能选的灰着、
 *   为什么写在同一行后面）；主 agent 在出字时多一行「什么时候退」（缺省那一项照那台）；那台没给这一行 ⇒ 交现在退（此刻空着就是现在退，不替人选等）。读中主按钮灰着；回包没有项 · 问不成 ⇒ 只写为什么、
 *   没有主按钮。选项的字都是那台写好的，这里不写死。宿主报那条会话的忙闲变了（[`SaidEdit.activity`]）⇒ 再问一次、照新回包重摆
 *   （选过的那一项还在就留着）；界面自己不判在不在干活。
 * - 一个主按钮「回退并发送」（回车同它 · Shift+回车换行 · Esc 收起、草稿留着）⇒ 带 `rewind {to, how, when}` 的那一句交给输入队那一份待发
 *   （宿主给的 [`SaidEditIo.send`]：同编号重交 · 回执才算出去）。等回执时主按钮「发送中」灰着、选项锁住。
 *   回执到了 ⇒ 草稿清掉、编辑框收起；那台拒了 ⇒ 框不收、那一句错误色写在按钮上方；在飞时从那一排撤成了 ⇒ 框不收、字留着；没回执 ⇒ 编辑框收起、草稿留着，
 *   气泡末尾一行小字指向待发那一排（那一句在待发里，这里不另记）。之后回执到了 · 那台说已送（接上重交的 · 撤没撤成的）⇒ 草稿照样清掉。
 *   送没送进说不清（那台答 `cut`、名单里也没有）⇒ 编辑框收起、草稿留着，气泡末尾那一行照 `beQueue.said.unclear` 说；
 *   再开框［回退并发送］灰着（待发成品的 `editUnclear` 里有这一句）、上方照说那一句（不另铸编号再交一版：上一版若已进去就退两次）；在那一排撤掉它才解开（同手机 `SaidEdit.kt`）。
 * - 上一版还撤着（待发成品的 `editHeld` 里有这一句：本机后端那张桌子记着，重开 · 断过也接着问）⇒ 主按钮灰着、按钮上方照那台成品的 `rewindHeld` 摆
 *   （成品还没到 ⇒ 只灰着）：那台可能已退过、送过，再交一版说不清（同手机 `SaidEdit.kt`）。那台答了（成没成）当场解开；接着问没答复 ⇒ 仍撤着、仍灰着。
 *   撤成了的那一版字留在草稿（[`hasEditDraft`]）；草稿已不在（回执先到、照它删了）⇒ 输入框接回那一版的字，不丢。
 * - 卡上那颗「编辑」只往上冒一个 [`SAID_EDIT_EVENT`]（带那一句），由宿主接住开编辑器：卡不认识编辑器，只读窗口不挂它就不出。
 */
import { copyText } from "../../../copy-table";
import { el } from "../../../kit/el";
import { button, setBusy, setDisabled } from "../../../kit/button";
import { radio } from "../../../kit/switch";
import { saidOf } from "../../../kit/detail";
import { imeComposing } from "../../../keybindings/ime";
import { dispatcher, type OverlayHandle } from "../../../keybindings/registry";
import { LS_KEYS, safeGetJson, safeSetJson } from "../../../local-storage";
import { outbox as mainOutbox, type Failed, type Outbox } from "./outbox";
import type { Machine } from "../../../ipc/origin";
import type { OutboxEnd } from "../../../generated/sessions/OutboxEnd";
import type { Rewind } from "../../../generated/sessions/Rewind";
import type { RewindOptions } from "../../../generated/sessions/RewindOptions";
import s from "./said-edit.module.css";

/** 被编辑的那一句：哪台 · 哪条会话 · 记录里那一行的 id（即 `uuid`）· 原文。 */
export interface SaidAt {
  origin: Machine;
  sid: string;
  id: string;
  text: string;
}

/** 编辑器要的两口：问选项（退到 `to` 那一句之前）· 把改好的那一句（带 `rewind`）交给输入队那一份待发。 */
export interface SaidEditIo {
  options(origin: Machine, sid: string, to: string): Promise<RewindOptions>;
  send(origin: Machine, sid: string, text: string, rewind: Rewind): Promise<OutboxEnd | Failed>;
}

/** 卡上「编辑」点了往上冒的事件（`detail.at` 是那一句）。 */
export const SAID_EDIT_EVENT = "said-edit";

/** 给人说的那一句的卡挂上「编辑」（贴在气泡左边，悬停才显）。 */
export function markEditable(card: HTMLElement, at: SaidAt): void {
  const b = button({
    label: copyText("rsFilewinEditor.label.edit"),
    kind: "ghost",
    size: "compact",
    onClick: () => card.dispatchEvent(new CustomEvent(SAID_EDIT_EVENT, { bubbles: true, detail: { at } })),
  });
  // 悬停才显：同分叉按钮那一套（全局 `styles.css` 的 `.has-said-edit:hover .said-edit-btn`）。
  b.classList.add("said-edit-btn");
  b.dataset.role = "said-edit";
  card.classList.add("has-said-edit");
  // 人说的那一句的卡头不显（`.card-user .card-header`），按钮直接挂在气泡上、贴在它左边。
  card.appendChild(b);
}

/** 草稿那一格的键：那台 ＋ 会话 ＋ 那一句。 */
const draftKey = (at: Omit<SaidAt, "text">): string => `${at.origin}\u0000${at.sid}\u0000${at.id}`;

function drafts(): Record<string, string> {
  const v = safeGetJson<Record<string, unknown>>(LS_KEYS.saidEditDrafts);
  const out: Record<string, string> = {};
  if (v !== null && typeof v === "object") for (const [k, t] of Object.entries(v)) if (typeof t === "string") out[k] = t;
  return out;
}

/** 那一句此刻有没有编辑草稿（撤成了的那一版字留在这里；没有 ⇒ 输入框接回那一版的字）。 */
export function hasEditDraft(at: Omit<SaidAt, "text">): boolean {
  return draftKey(at) in drafts();
}

function saveDraft(at: Omit<SaidAt, "text">, text: string | null): void {
  const all = drafts();
  if (text === null) delete all[draftKey(at)];
  else all[draftKey(at)] = text;
  safeSetJson(LS_KEYS.saidEditDrafts, all);
}

/** 流里一张卡所在的那一行（`.stream-content` 的直接子元素；不在流里 ⇒ 卡自己）。 */
function rowOf(card: HTMLElement): HTMLElement {
  let e: HTMLElement = card;
  while (e.parentElement !== null && !e.parentElement.classList.contains("stream-content")) e = e.parentElement;
  return e.parentElement === null ? card : e;
}

/** 开着的那一个编辑框（`body` 是编辑时摘下的气泡正文，收起时放回原处）。 */
interface Open {
  at: SaidAt;
  card: HTMLElement;
  editor: HTMLElement;
  body: HTMLElement | null;
  faded: HTMLElement[];
  box: HTMLTextAreaElement;
  pick: HTMLElement;
  refused: HTMLElement;
  /** 上一版还撤着时按钮上方那一句（那台成品的 `rewindHeld`）。 */
  held: HTMLElement;
  foot: HTMLElement;
  confirm: HTMLButtonElement;
  overlay: OverlayHandle;
  /** 选上的那一项「怎么退」（回包里没有能选的 ⇒ 不在，没有主按钮）。 */
  how?: Rewind["how"];
  /** 选上的那一项「什么时候退」（那台没给这一行 ⇒ 不在，交现在退）。 */
  when?: Rewind["when"];
  /** 第几问：晚到的旧回包不摆。 */
  asked: number;
  /** 退法问到过（有能选的）：主按钮不再是「正在读取」灰着。 */
  loaded: boolean;
  sending: boolean;
}

/** 被编辑那一句后面的卡淡到多少。 */
const FADE = "0.35";

export class SaidEdit {
  private open_: Open | null = null;
  /** 各会话上一次报来的「在干什么」（只比变没变，不判它是什么）。 */
  private readonly doing = new Map<string, string | undefined>();
  /** 各台上一版还撤着时那一句（机器成品 `rewindHeld`）。 */
  private readonly rewindHeld = new Map<string, string>();

  constructor(
    private readonly io: SaidEditIo,
    private readonly outbox: Outbox = mainOutbox,
  ) {
    // 撤着那一条起落（落盘读回 · 撤完）⇒ 开着的框跟着灰 · 解开。
    this.outbox.onChange(() => this.gate());
    // 编辑的那一句之后才有了结局（接上重交的回执 · 名单说已送 · 撤没撤成）⇒ 它的草稿清掉。
    this.outbox.onSettled((origin, o, end) => {
      if (o.rewindTo !== undefined && (end.at === "receipt" || end.at === "sent")) saveDraft({ origin, sid: o.sid, id: o.rewindTo }, null);
    });
    this.outbox.start();
  }

  /** 一台的状态成品来了（宿主跟着机器条一起交）：记下它的 `rewindHeld`，开着那台的框照它重摆。 */
  machineChanged(origin: string, m: { readonly rewindHeld: string }): void {
    if (this.rewindHeld.get(origin) === m.rewindHeld) return;
    this.rewindHeld.set(origin, m.rewindHeld);
    if (this.open_?.at.origin === origin) this.gate();
  }

  /**
   * 主按钮此刻能不能点：退法还没问到 ⇒「正在读取」灰着；上一版还撤着 ⇒ 灰着、按钮上方摆那台的 `rewindHeld`；都不是 ⇒ 能点。
   * 交着（发送中）不动它；没有主按钮（退不了）只管那一句。
   */
  private gate(o: Open | null = this.open_): void {
    if (o === null || o !== this.open_ || o.sending) return;
    // 上一版送没送进说不清 ⇒ 照实说说不清（不另铸编号再交一版）；上一版还撤着 ⇒ 照那台成品的 `rewindHeld`。
    const unclear = this.outbox.editUnclear(o.at.origin, o.at.sid, o.at.id);
    const held = this.outbox.editHeld(o.at.origin, o.at.sid, o.at.id);
    const why = unclear ? copyText("beQueue.said.unclear") : held ? (this.rewindHeld.get(o.at.origin) ?? "") : null;
    if (why !== null && why !== "") {
      o.held.textContent = why;
      if (!o.held.isConnected) o.foot.before(o.held);
    } else o.held.remove();
    setDisabled(o.confirm, o.loaded ? why : copyText("saidEdit.pick.loading"));
  }

  /** 宿主报来那条会话此刻在干什么（会话脸上那一格）：开着它的编辑框、值变了 ⇒ 再问一次退法。 */
  activity(sid: string, doing: string | undefined): void {
    const had = this.doing.has(sid);
    const was = this.doing.get(sid);
    this.doing.set(sid, doing);
    const o = this.open_;
    if (!had || was === doing || o === null || o.at.sid !== sid || o.sending) return;
    void this.ask(o);
  }

  /** 在 `card` 上就地编辑 `at` 那一句（开着别的 ⇒ 先收起那一个）；当场问退法。 */
  open(card: HTMLElement, at: SaidAt): void {
    this.close();
    card.querySelector(':scope > [data-role="said-edit-pending"]')?.remove();
    const body = card.querySelector<HTMLElement>(".card-body");
    const editor = el("div", s.editor);
    const box = el("textarea", s.box);
    box.dataset.role = "said-edit-box";
    box.value = drafts()[draftKey(at)] ?? at.text;
    box.addEventListener("input", () => saveDraft(at, box.value));
    const pick = el("div", s.pick);
    const refused = el("p", s.error);
    refused.dataset.role = "said-edit-refused";
    const held = el("p", s.note);
    held.dataset.role = "said-edit-held";
    const cancel = button({ label: copyText("kit.dialog.cancel"), onClick: () => this.close() });
    cancel.dataset.role = "said-edit-cancel";
    const confirm = button({ label: copyText("saidEdit.pick.confirm"), kind: "primary", onClick: () => void this.submit(o) });
    confirm.dataset.role = "said-edit-confirm";
    const foot = el("div", s.foot);
    foot.append(el("span", s.keys, copyText("saidEdit.bar.keys")), cancel, confirm);
    editor.append(el("p", s.hint, copyText("saidEdit.bar.hint")), box, pick, foot);
    // 正文先摘下（收起时放回原处），编辑框占它的位置。
    if (body !== null) body.replaceWith(editor);
    else card.appendChild(editor);
    const faded: HTMLElement[] = [];
    for (let n = rowOf(card).nextElementSibling; n !== null; n = n.nextElementSibling) {
      if (!(n instanceof HTMLElement)) continue;
      n.dataset.saidEditAfter = "1";
      n.style.opacity = FADE;
      faded.push(n);
    }
    // Esc 走浮层栈：只收这个框，不连带关别的。
    const overlay: OverlayHandle = {
      handleEsc: () => {
        if (this.open_ === o) this.close();
      },
      passes: "all",
    };
    const o: Open = { at, card, editor, body, faded, box, pick, refused, held, foot, confirm, overlay, asked: 0, loaded: false, sending: false };
    box.addEventListener("keydown", (ev) => {
      if (imeComposing(ev)) return;
      if (ev.key === "Enter" && !ev.shiftKey) {
        ev.preventDefault();
        void this.submit(o);
      }
    });
    this.open_ = o;
    dispatcher.pushOverlay(overlay);
    box.focus();
    pick.replaceChildren(el("p", s.note, copyText("saidEdit.pick.loading")));
    this.gate(o);
    void this.ask(o);
  }

  /** 收起编辑框：正文回来、后面的卡不再淡（草稿留着）。 */
  close(): void {
    const o = this.open_;
    if (o === null) return;
    this.open_ = null;
    dispatcher.popOverlay(o.overlay);
    if (o.body !== null) o.editor.replaceWith(o.body);
    else o.editor.remove();
    for (const n of o.faded) {
      delete n.dataset.saidEditAfter;
      n.style.opacity = "";
    }
  }

  /** 问那台此刻给哪几项，就地摆出来（选过的那一项还在且能选 ⇒ 留着）。 */
  private async ask(o: Open): Promise<void> {
    const n = ++o.asked;
    let got: RewindOptions;
    try {
      got = await this.io.options(o.at.origin, o.at.sid, o.at.id);
    } catch (e) {
      if (this.open_ === o && o.asked === n) this.only(o, saidOf(e));
      return;
    }
    if (this.open_ !== o || o.asked !== n || o.sending) return;
    if (got.how.length === 0) return this.only(o, got.said ?? "");
    const can = got.how.filter((r) => r.enabled);
    o.how = (can.find((r) => r.how === o.how) ?? can.find((r) => r.default) ?? can[0])?.how;
    o.when = (got.when.find((r) => r.when === o.when) ?? got.when.find((r) => r.default) ?? got.when[0])?.when;
    const [hows, howOpts] = this.group(copyText("saidEdit.pick.how"));
    for (const r of got.how) {
      const row = radio("said-edit-how", r.text, r.how === o.how, () => (o.how = r.how));
      if (!r.enabled) {
        // 不能选：灰着、点不了，那台那一句为什么写在同一行后面。
        row.setAttribute("aria-disabled", "true");
        row.querySelector("input")!.disabled = true;
        if (r.why !== undefined) row.appendChild(el("span", s.why, r.why));
      }
      howOpts.appendChild(row);
    }
    const rows: HTMLElement[] = [hows];
    if (got.when.length > 0) {
      const [whens, whenOpts] = this.group(copyText("saidEdit.pick.when"));
      for (const r of got.when) whenOpts.appendChild(radio("said-edit-when", r.text, r.when === o.when, () => (o.when = r.when)));
      rows.push(whens);
    }
    if (got.said !== undefined) rows.push(el("p", s.note, got.said));
    o.pick.replaceChildren(...rows);
    // 一项都不能选 ⇒ 只摆出来（各带为什么），没有主按钮。
    if (o.how === undefined) o.confirm.remove();
    else {
      if (!o.confirm.isConnected) o.foot.appendChild(o.confirm);
      o.loaded = true;
      this.gate(o);
    }
  }

  /** 「回退方式」那样的一组：左边名字、右边几项（回 [整组, 放几项的那一格]）。 */
  private group(name: string): [HTMLElement, HTMLElement] {
    const g = el("div", s.group);
    g.setAttribute("role", "radiogroup");
    g.setAttribute("aria-label", name);
    const opts = el("div", s.opts);
    g.append(el("span", s.label, name), opts);
    return [g, opts];
  }

  /** 退不了（空项 · 拒 · 离线）：只写为什么，没有主按钮。 */
  private only(o: Open, why: string): void {
    o.how = undefined;
    o.pick.replaceChildren(el("p", s.note, why));
    o.confirm.remove();
  }

  /** 「回退并发送」（主按钮 · 回车）：带 `rewind` 的那一句交出去，照结局收起或留着。 */
  private async submit(o: Open): Promise<void> {
    const how = o.how;
    if (this.open_ !== o || o.sending || how === undefined || o.confirm.getAttribute("aria-disabled") === "true") return;
    o.sending = true;
    o.refused.remove();
    setBusy(o.confirm, copyText("mobChat.delivery.sending"));
    const locked = [...o.pick.querySelectorAll("input")].filter((i) => !i.disabled);
    for (const i of locked) i.disabled = true;
    const text = o.box.value;
    // 没回执 · 说不清时气泡末尾那一行（先建好；交出去之后只决定挂不挂、说哪一句）。
    const mark = el("p", s.pending);
    mark.dataset.role = "said-edit-pending";
    const end = await this.io.send(o.at.origin, o.at.sid, text, { to: o.at.id, how, when: o.when ?? "now" });
    // 那台说已送进（在飞时名单说已送）同回执到了。
    saveDraft(o.at, end.at === "receipt" || end.at === "sent" ? null : text);
    o.sending = false;
    setBusy(o.confirm, null);
    for (const i of locked) i.disabled = false;
    if (end.at === "refused" || end.at === "failed") {
      // 那台（或本机后端）那一句写在按钮上方。
      o.refused.textContent = end.said;
      o.foot.before(o.refused);
      this.gate(o);
      return;
    }
    // 撤了（在飞时从那一排撤成了）：不在待发里、也没送出去 ⇒ 框不收、字留着，不挂「待发」。
    if (end.at === "cancelled") return;
    if (this.open_ === o) this.close();
    // 没回执 ⇒ 指向待发那一排（接上照原编号再交）；说不清 ⇒ 照实说（不再交，再开框［回退并发送］灰着）。
    if (end.at === "none" || end.at === "unclear") {
      mark.textContent = end.at === "none" ? copyText("saidEdit.card.pending") : copyText("beQueue.said.unclear");
      o.card.appendChild(mark);
    }
  }
}
