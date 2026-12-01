/**
 * 屏幕一格：选中那一块屏的画面 · 接手 / 交回 · 截一张给 agent · 屏名与在哪台 · 底下一行说此刻怎样。
 *
 * - 接手 ＝ 另开一条带 hold 的流，开成之后才关旧的那条（画面不白）；交回 ＝ 同样另开不带 hold 的；关掉这一格 · 断了都等于交回（锁随流放）。
 * - 别处持有（名单说有人持有、又不是这一格）⇒［接手］置灰。带 hold 的没开成 ⇒ 旧的那条照看、出那一句的提示。
 * - 断了：画面留最后一帧，盖一层说那一句 ＋［复制详情］＋［重连］，不自动重连。
 * - 名单那一行带 `operator`（屏的操作者会话）⇒ 头上多一颗［操作者会话］，点了交 `goOperator`（关屏幕那一层 · 切到那条会话由视图做）。
 * - 口子：`show`（哪台 ＋ 名单那一行）· `update`（行换了只改按钮与字）· `drop`（收）· `holds`（此刻持有着哪块）；
 *   持有 · 连上 · 断了变了叫 `moved`（名单照它重画徽标）。
 */
import { copyText } from "../../copy-table";
import { machineName } from "../../ipc/chan-caller";
import type { Machine } from "../../ipc/origin";
import { button, setDisabled } from "../../kit/button";
import { copyDetailButton } from "../../kit/detail";
import { el } from "../../kit/el";
import { place } from "../../kit/morph";
import { statusDot, setDot, type MachineDotState } from "../../kit/status-dot";
import { failToast, toast } from "../../kit/toast";
import type { ScreenRow } from "../../generated/screens/ScreenRow";
import type { RfbChannel } from "./rfb-channel";
import type { Picture, ScreensReads } from "./screens-reads";
import s from "./screens.module.css";

/** 底下那一行此刻说哪一样。 */
export type CellState = "connecting" | "viewing" | "holding" | "elsewhere" | "ended";

const DOT: Record<CellState, MachineDotState> = {
  connecting: "unknown",
  viewing: "up",
  holding: "up",
  elsewhere: "needs-you",
  ended: "failed",
};

const STATE_WORDS: Record<CellState, () => string> = {
  connecting: () => copyText("machineState.word.connecting"),
  viewing: () => copyText("screensView.state.viewing"),
  holding: () => copyText("screensView.state.holding"),
  elsewhere: () => copyText("screensView.state.elsewhere"),
  ended: () => copyText("detail.value.notConnected"),
};

/** 一条流 ＋ 接在它上面的画面。 */
interface Live {
  ch: RfbChannel;
  pic: Picture | null;
  hold: boolean;
  frame: HTMLElement;
  up: boolean;
  /** 已收掉（收的那一下 noVNC 同步叫的「断了」不再算）。 */
  retired: boolean;
}

export class ScreenCell {
  readonly element: HTMLElement;
  private readonly nameEl = el("span", s.scName);
  private readonly whereEl = el("span", s.scWhere);
  private readonly sizeEl = el("span", s.scWhere);
  private readonly takeBtn: HTMLButtonElement;
  private readonly releaseBtn: HTMLButtonElement;
  private readonly giveBtn: HTMLButtonElement;
  private readonly operatorBtn: HTMLButtonElement;
  /** ［操作者会话］那一格（行里没有操作者 ⇒ 空）。 */
  private readonly operatorSlot = el("span");
  /** ［接手］与［交回］轮换摆的那一格。 */
  private readonly holdSlot = el("span");
  private readonly picEl = el("div", s.scPic);
  private readonly coverEl = el("div", s.scCover);
  private readonly stateEl = el("span", s.scStateText);
  private readonly dotEl = statusDot("unknown", null, "compact");
  /** 此刻看的那一块（哪台 ＋ 名单那一行）；没在看 ⇒ `null`。 */
  private at: { origin: Machine; row: ScreenRow } | null = null;
  /** 正画着的那一条。 */
  private live: Live | null = null;
  /** 正在开、还没换上来的那一条（换上来之前旧画面留着）。 */
  private pending: Live | null = null;
  private state: CellState = "connecting";

  constructor(
    private readonly reads: ScreensReads,
    private readonly moved: () => void,
    private readonly goOperator: (origin: Machine, sid: string) => void,
  ) {
    this.takeBtn = button({ label: copyText("screensView.cell.take"), kind: "primary", onClick: () => this.switchHold(true) });
    this.takeBtn.dataset.take = "";
    this.releaseBtn = button({ label: copyText("speaker.tag.handback"), kind: "secondary", onClick: () => this.switchHold(false) });
    this.releaseBtn.dataset.release = "";
    this.giveBtn = button({ label: copyText("screensView.cell.give"), kind: "ghost", onClick: () => void this.give() });
    this.giveBtn.dataset.give = "";
    this.operatorBtn = button({ label: copyText("screensView.cell.operator"), kind: "ghost", onClick: () => this.toOperator() });
    this.operatorBtn.dataset.operator = "";
    const head = el("div", s.scHead);
    head.append(this.nameEl, this.whereEl, this.sizeEl, el("span", s.scSpacer), this.operatorSlot, this.holdSlot, this.giveBtn);
    this.coverEl.toggleAttribute("data-shown", false);
    this.coverEl.dataset.cover = "";
    this.picEl.append(this.coverEl);
    const foot = el("div", s.scFoot);
    this.stateEl.dataset.foot = "";
    foot.append(this.dotEl, this.stateEl);
    this.element = el("div", s.scCell);
    this.element.append(head, this.picEl, foot);
  }

  /** 这一格此刻是不是持有着那块屏。 */
  holds(origin: Machine, screen: string): boolean {
    return this.at?.origin === origin && this.at.row.screen === screen && this.live !== null && this.live.hold && this.live.up;
  }

  /** 看这一块：换了一块 ⇒ 收旧的、开新的（不带 hold）；同一块 ⇒ 只换那一行。 */
  show(origin: Machine, row: ScreenRow): void {
    const same = this.at?.origin === origin && this.at.row.screen === row.screen;
    this.at = { origin, row };
    this.nameEl.textContent = row.screen;
    this.whereEl.textContent = machineName(origin);
    this.sizeEl.textContent = row.size;
    if (!same) {
      this.end();
      this.state = "connecting";
      this.open(false);
    }
    this.paint();
  }

  /** 名单里那一行换了（持有 · 主人变了）：只改按钮与那一行字。 */
  update(row: ScreenRow): void {
    if (this.at === null || this.at.row.screen !== row.screen) return;
    this.at = { origin: this.at.origin, row };
    this.paint();
  }

  /** 收掉（关流 ＝ 交回）。 */
  drop(): void {
    this.end();
    this.at = null;
  }

  private open(hold: boolean): void {
    if (this.at === null) return;
    if (this.pending !== null) this.retire(this.pending);
    const ch = this.reads.channel(this.at.origin, this.at.row.screen, hold);
    const frame = el("div", s.scFrame);
    frame.toggleAttribute("data-waiting", this.live !== null);
    this.picEl.insertBefore(frame, this.coverEl);
    const next: Live = { ch, pic: null, hold, frame, up: false, retired: false };
    this.pending = next;
    next.pic = this.reads.picture(frame, ch, { connected: () => this.connected(next), ended: () => this.ended(next) });
    next.pic.setViewOnly(!hold);
  }

  private connected(l: Live): void {
    if (l.retired || this.pending !== l) return;
    this.pending = null;
    const old = this.live;
    this.live = l;
    l.up = true;
    l.frame.toggleAttribute("data-waiting", false);
    this.coverEl.toggleAttribute("data-shown", false);
    if (old !== null) this.retire(old);
    this.state = l.hold ? "holding" : "viewing";
    this.paint();
    this.moved();
  }

  private ended(l: Live): void {
    if (l.retired) return;
    if (this.pending === l) {
      this.pending = null;
      if (this.live !== null && this.live.up) {
        // 换的那一条没开成（多半是带 hold 被拒）：旧的那条照看，出那一句。
        this.retire(l);
        failToast(copyText("screensView.cell.switchFailed"), Object.assign(new Error(l.ch.said ?? ""), { detail: l.ch.detail }));
        this.paint();
        return;
      }
      if (this.live !== null) this.retire(this.live);
      this.live = l;
    }
    if (this.live !== l) return;
    l.up = false;
    this.state = "ended";
    const said = l.ch.said ?? copyText("detail.value.notConnected");
    const copy = copyDetailButton(said, l.ch.detail);
    this.coverEl.replaceChildren(
      el("div", s.scCoverSaid, said),
      ...(copy === null ? [] : [copy]),
      button({ label: copyText("screensView.cell.reconnect"), kind: "secondary", onClick: () => this.reconnect() }),
    );
    this.coverEl.toggleAttribute("data-shown", true);
    this.paint();
    this.moved();
  }

  private reconnect(): void {
    this.end();
    this.state = "connecting";
    this.open(false);
    this.paint();
  }

  private retire(l: Live): void {
    if (l.retired) return;
    l.retired = true;
    l.pic?.drop();
    l.ch.close();
    l.frame.remove();
  }

  private end(): void {
    if (this.pending !== null) this.retire(this.pending);
    if (this.live !== null) this.retire(this.live);
    this.pending = null;
    this.live = null;
    this.coverEl.toggleAttribute("data-shown", false);
  }

  private switchHold(hold: boolean): void {
    const b = hold ? this.takeBtn : this.releaseBtn;
    if (b.getAttribute("aria-disabled") === "true") return;
    this.open(hold);
  }

  private async give(): Promise<void> {
    if (this.at === null || this.giveBtn.getAttribute("aria-disabled") === "true") return;
    try {
      await this.reads.give(this.at.origin, this.at.row.screen);
      toast(copyText("screensView.cell.given"), "", { level: "success" });
    } catch (e) {
      failToast(copyText("screensView.cell.giveFailed"), e);
    }
  }

  private toOperator(): void {
    const op = this.at?.row.operator;
    if (this.at === null || op === undefined) return;
    this.goOperator(this.at.origin, op);
  }

  private paint(): void {
    const op = this.at?.row.operator;
    const wantOp = op === undefined ? [] : [this.operatorBtn];
    if (this.operatorSlot.firstChild !== (wantOp[0] ?? null)) place(this.operatorSlot, wantOp);
    const mine = this.live !== null && this.live.hold && this.live.up;
    const elsewhere = this.at !== null && this.at.row.held && !mine;
    const shown: CellState = this.state === "viewing" && elsewhere ? "elsewhere" : this.state;
    this.element.dataset.state = shown;
    this.stateEl.textContent = STATE_WORDS[shown]();
    setDot(this.dotEl, DOT[shown], STATE_WORDS[shown]());
    this.picEl.dataset.held = String(mine);
    const want = mine ? this.releaseBtn : this.takeBtn;
    if (this.holdSlot.firstChild !== want) place(this.holdSlot, [want]);
    const up = this.live !== null && this.live.up;
    setDisabled(this.takeBtn, elsewhere ? copyText("screensView.cell.heldElsewhere") : up ? null : copyText("screensView.cell.notConnected"));
  }
}
