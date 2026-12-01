/**
 * **消息流底下的输入框**（说一句只在这一处：聊天是主体、终端是逃生口；手机聊天屏同形）。跟着当前标签页走。
 *
 * - 一行：［＋］附件 · 字 · ➤；Enter 发（自动重复的不算）、Shift+Enter 换行，组字时回车归输入法；Esc（层栈那一处，框登记成不属于任何一层的输入框）焦点还给消息流。
 *   会话页空闲时 Enter 进框（`composer.focus`，宿主绑）。没发的字按会话各记一份。
 * - 打 `/` ⇒ 框上方浮出补全列表（`compose-complete.ts`，判法在后端 `compose-hint`）：开着时 ↑↓ · Tab · Enter 归它。
 * - shell 模式（进不进照 `compose-hint` 回包的 `shell`，那台判好）：进了 ⇒ 框左头出标、框里开头那个前缀拿掉、占位与悬停提示换那台那一句；
 *   模式里问的字与交出去的那一句都是「前缀 ＋ 框里的字」，不带附件（［＋］灰）、Shift+Enter 不换行、框空也不换 ■；
 *   框空时退格 · 交出去 · 切会话 · ↑ 翻看 ⇒ 出模式。
 * - 框空（或光标在第一行开头）时 ↑ 翻这条会话自己发过的那几句（[`Composer.flip`]），↓ 回来，翻到底回原草稿；一改字就脱离。
 * - 一轮在跑（脸上 `can.stop`，那台判好）、框里没字也没附件 ⇒ ➤ 换成 ■（同手机，二选一）：点了交 `session-interrupt`（不进队、不靠持有输入）；
 *   送到了 · 不知道送没送到 ⇒ 不说（看记录）；那台拒了 · 没送成 ⇒ 框下写那台那一句。说不了（框灰着）也照样能停。
 * - 上方一排（`queue-row.ts`）：那台推来的整份队列名单（那台写的那一句 ·［撤回］）＋ 这一端的待发（`outbox.ts`：本机后端那张待发桌子的成品行，
 *   那一句 · 淡着 · 错误色都照它写好的，这里不挑字）；名单交待发（只交编号），送进去了的由桌子摘掉；
 *   ［撤回］待发交桌子去问那台（撤着落在桌子那边，那台接上照原编号接着问）：撤成了（或那台拒过的）字回到输入框（框里已有别的字 ⇒ 另起一行接在后面），
 *   没撤成 ⇒ 字不回框、框下照摆撤回包里那台那一句；没答复 ⇒ 字不回框、框下写那一句。结局都照成品里那一条（一条只说一次）。
 *   那台离线（机器成品，宿主经 `machineChanged` 交来）⇒ 照手上那一份淡着画、排头写名单是上次所知；
 *   那一排只摆撤得回的（名单里已送进的那几条不进）；名单全部各态 ＋ 待发同一串（`queueLines`）另画在此刻标签页消息流末尾（`pending-tail.ts`，
 *   一句一条淡色气泡 ＋ 小字），记录里那一条到了（`sent` 交了它）才收；
 *   再上一排是附件（`attach-row.ts`，拖到主区上（宿主经 `takeDrops` 交落点）· 粘贴 · ［＋］进同一排）。
 * - 交出只走待发（`outbox-say`，本机后端交那台的 `session-queue-put`）：回执到了（或名单 `sent` 里有它 · 撤的那一问没撤成）⇒ 字与 chip 一起清、框下不另写（那一句此刻什么样只在那一排照名单说）；那台拒了 ⇒ 字留着，那一句留在那一排、那一行写那台那一句（错误色，撤或再发）；
 *   没回执 ⇒ 留在待发（那一排那一行说，框下不另起一行），那台接上照原编号重交（不挂在这条会话开没开着）。
 * - 能不能说只读脸上的 `can.say`（那台判好、`why` 写好）：不能 ⇒ 框灰着、占位就是那一句；去终端只有会话头「终端」那一颗，框旁不另放。
 *   那台离线照常可写可发（成待发，占位写「连上后送」）；已结束能恢复的 ⇒ 可写，发一句 ＝ 先恢复（落后台）再把这句交进它的队。
 */
import { copyText } from "../../../copy-table";
import { machineName, offlineSaid, settleTyped } from "../../../control-said";
import { canResume, canStop, isLive } from "../face-can";
import { budgetWithin, callTyped } from "../../../ipc/chan-caller";
import { sentOf, type TerminalSent } from "../terminals/terminal-reads";
import type { Tab } from "../tab-model";
import type { Machine } from "../../../ipc/origin";
import type { QueueList } from "../../../generated/sessions/QueueList";
import { hasEditDraft } from "./said-edit";
import { AttachDraft, channelIo, type AttachIo } from "./attach-draft";
import { AttachRow } from "./attach-row";
import { QueueRow, queueLines, type PendingLine, type QueueLine } from "./queue-row";
import { paintPendingTail } from "./pending-tail";
import { outbox as mainOutbox, type Ended, type Outbox, type Settle, type Withdrawn } from "./outbox";
import { CHANNEL_CANCEL, CHANNEL_READ, CHANNEL_WATCH, pendingKey, type QueueCancelFn, type QueueMoved, type QueueReadFn, type QueueWatchFn } from "./session-queue";
import { el } from "../../../kit/el";
import { tag } from "../../../kit/badge";
import { button, setBusy, setDisabled } from "../../../kit/button";
import { copyDetailButton, detailOf, saidOf } from "../../../kit/detail";
import { LS_KEYS, safeGetJson, safeSetJson } from "../../../local-storage";
import { dispatcher } from "../../../keybindings/registry";
import { CHANNEL_HINT, ComposeComplete, type HintFn } from "./compose-complete";
import { confirmDialog, type ConfirmFn } from "../../../kit/dialog";
import type { ComposeRow } from "../../../generated/sessions/ComposeRow";
import type { ShellMode } from "../../../generated/sessions/ShellMode";
import s from "./composer.module.css";

/**
 * 打到一半的字：按「那台 ＋ 会话」一格，落本地存储（重开还在；这扇窗的界面便利，读不到 ⇒ 框空）。空串 ⇒ 删那一格。
 * 每次改都整份写回（格数就是开过几条会话，小）。
 */
class DraftBook {
  private readonly m: Map<string, string>;
  constructor() {
    const saved = safeGetJson<Record<string, unknown>>(LS_KEYS.composerDrafts);
    this.m = new Map(Object.entries(saved ?? {}).filter((e): e is [string, string] => typeof e[1] === "string" && e[1] !== ""));
  }
  get(key: string): string | undefined {
    return this.m.get(key);
  }
  set(key: string, text: string): void {
    if ((this.m.get(key) ?? "") === text) return;
    if (text === "") this.m.delete(key);
    else this.m.set(key, text);
    safeSetJson(LS_KEYS.composerDrafts, Object.fromEntries(this.m));
  }
  delete(key: string): void {
    this.set(key, "");
  }
}

/** 输入框要的几口（缺省走通道；测试换成假的）。 */
export interface ComposerReads {
  /** 会话在那台时附件那几口（字节交壳 · 名单交本机后端）。 */
  io(origin: Machine): AttachIo;
  /** 读那条会话此刻的名单（`session-queue-read`）。 */
  read: QueueReadFn;
  /** 撤队里一条（`session-queue-cancel`）。 */
  cancel: QueueCancelFn;
  /** 订那台的 `changed {session_queue}`。 */
  watch: QueueWatchFn;
}

export const CHANNEL_COMPOSER: ComposerReads = { io: channelIo, read: CHANNEL_READ, cancel: CHANNEL_CANCEL, watch: CHANNEL_WATCH };

/** ■：中断那条会话这一轮（`session-interrupt`）；回包同送字送键。没送成 ⇒ 抛（那一句后端写好）。 */
export type InterruptFn = (origin: Machine, sid: string) => Promise<TerminalSent>;

/** ■ 的期限（同送字送键）。 */
const INTERRUPT_BUDGET_MS = 20_000;

export const CHANNEL_INTERRUPT: InterruptFn = async (origin, sid) =>
  sentOf(await settleTyped(origin, "session-interrupt", callTyped(origin, "session-interrupt", { sid }, budgetWithin(INTERRUPT_BUDGET_MS))));

export interface ComposerHost {
  /** 此刻的标签页（占位标签页显着 · 没有 ⇒ `null`，框收起）。 */
  active(): Tab | null;
  /** 已结束的会话里发一句：先恢复它（落后台）；成了回 `true`。 */
  resume(sid: string): Promise<boolean>;
  /** Esc：焦点还给消息流。 */
  focusStream(): void;
  /** 框多高（消息流底下让出这么多）。 */
  room?(px: number): void;
}

/** 框最多长到几行（再多框内滚）。 */
const MAX_ROWS = 8;

/** 框下那一行：■ 没送成 · 撤回没成那几句（那台写好的，可带复制详情）。 */
type Note = { text: string; detail?: string };

export class Composer {
  readonly el: HTMLElement;
  private readonly box: HTMLTextAreaElement;
  private readonly sendBtn: HTMLButtonElement;
  private readonly sendLabel = copyText("mobChat.input.send");
  /** ■（一轮在跑、框里没字没附件时顶替 ➤）。 */
  private readonly stopBtn: HTMLButtonElement;
  private readonly stopLabel = copyText("composer.input.stop");
  private stopping = false;
  /** 输入那一行：［＋］· 字 · ➤ / ■。 */
  private readonly outRow: HTMLElement;
  private readonly noteEl: HTMLElement;
  private readonly queueRow: QueueRow;
  /** 此刻画着消息流末尾那一串的那一块（此刻标签页流尾巴上待发那一块）。 */
  private tailHost: HTMLElement | null = null;
  private readonly attach: AttachRow;
  /** 打 `/` 那张补全列表（判法在后端 `compose-hint`）。 */
  private readonly complete: ComposeComplete;
  /** 此刻对着的那条会话（键 ＝ 那台 ＋ 会话）。 */
  private key: string | null = null;
  private readonly drafts = new DraftBook();
  private readonly attachDrafts = new Map<string, AttachDraft>();
  /** 此刻那条会话的名单（那台那一份；还没读到 ⇒ `null`）与它是哪一条。 */
  private queue: QueueList | null = null;
  private queueOf: string | null = null;
  /** 手上的名单换过几次（[`readQueue`] 认答复是不是问出去之后又换过）。 */
  private listGen = 0;
  /** 重问了几次（[`readQueue`] 只认最后那一问的答复）。 */
  private askSeq = 0;
  private watching: { origin: Machine; stop: () => void } | null = null;
  /** 此刻离线的那几台 ⇒ 连接层写好的离线那一句（机器成品 `offlineSaid`）。 */
  private readonly offline = new Map<string, string>();
  private note: Note | null = null;
  private sending = false;
  /** ➤ 此刻交着的那一句（字；那一问回来之前）：同一句先有了结局 ⇒ ➤ 当场解开。 */
  private saying: string | null = null;
  private lastRoom = -1;
  /** ↑ 翻自己发过的：此刻填着第几轮那一句 · 翻之前的草稿 · 填进去的原文；没在翻 ⇒ `null`。 */
  private flipAt: { turn: number; draft: string; shown: string } | null = null;
  /** 翻了几下（只认最后那一下的回包）。 */
  private flipAsk = 0;
  /** 此刻在 shell 模式里（那台回包的 `shell`）；不在 ⇒ `null`。 */
  private shell: ShellMode | null = null;
  /** 框左头那颗模式标（不在模式里收起）。 */
  private readonly shellMark: HTMLElement;
  /** 框上此刻的悬停提示（变了才写 title）。 */
  private tip = "";
  /** 问了几次 `compose-hint`（只认最后那一问的 `shell`）。 */
  private shellAsk = 0;

  constructor(
    private readonly host: ComposerHost,
    private readonly outbox: Outbox = mainOutbox,
    private readonly reads: ComposerReads = CHANNEL_COMPOSER,
    private readonly interrupt: InterruptFn = CHANNEL_INTERRUPT,
    hint: HintFn = CHANNEL_HINT,
    private readonly confirm: ConfirmFn = confirmDialog,
  ) {
    this.el = el("div", s.composer);
    this.el.dataset.role = "composer";
    const col = el("div", s.composerCol);
    this.queueRow = new QueueRow({ cancel: (id, text) => void this.cancelQueued(id, text), withdraw: (id) => this.withdraw(id) });
    this.attach = new AttachRow({
      draft: () => this.attachDraft(),
      target: () => {
        const t = this.host.active();
        return { title: t ? t.title : "", machine: t ? machineName(t.origin) : "" };
      },
      offline: () => this.offlineLine(),
      // shell 模式里附件不随这一句交：［＋］灰，理由就是标的字。
      blocked: () => this.sayNo() ?? this.shell?.mark ?? null,
    });
    this.box = el("textarea", s.composerBox);
    this.box.rows = 1;
    this.box.setAttribute("aria-label", copyText("composer.input.aria"));
    this.box.addEventListener("keydown", (ev) => this.onKey(ev));
    // 不属于任何一层的输入框：Esc（层栈那一处）⇒ 焦点还给消息流。
    dispatcher.homeInput(this.box, () => this.host.focusStream());
    this.box.addEventListener("input", (ev) => {
      this.onInput();
      // 组字中不问补全；组字结束那一下再问。
      if (!(ev as InputEvent).isComposing) void this.complete.update();
    });
    this.box.addEventListener("compositionend", () => void this.complete.update());
    // 光标挪了（还在不在第一个词里）：列表开着才重问。
    this.box.addEventListener("keyup", (ev) => {
      if (this.complete.open && (ev.key === "ArrowLeft" || ev.key === "ArrowRight" || ev.key === "Home" || ev.key === "End")) void this.complete.update();
    });
    this.box.addEventListener("paste", (ev) => {
      if (this.attach.paste(ev.clipboardData)) ev.preventDefault();
    });
    this.sendBtn = button({ label: this.sendLabel, kind: "icon", size: "compact", icon: "send", onClick: () => void this.send() });
    this.sendBtn.dataset.role = "composer-send";
    this.stopBtn = button({ label: this.stopLabel, kind: "icon", size: "compact", icon: "stop", onClick: () => void this.stop() });
    this.stopBtn.dataset.role = "composer-stop";
    this.outRow = el("div", s.composerRow);
    this.shellMark = tag("");
    this.shellMark.dataset.role = "composer-shell-mark";
    this.shellMark.style.display = "none";
    // 交给补全列表的那一问包一层：模式里问的是「前缀 ＋ 框里的字」（只用后端手上那份命令表）；回包的 `shell` 定进不进模式。
    const ask: HintFn = async (machine, sid, text, cursor, fresh) => {
      const lead = this.shell?.prefix ?? "";
      const n = ++this.shellAsk;
      const got = await hint(machine, sid, lead + text, cursor + lead.length, lead === "" && fresh);
      if (n === this.shellAsk) this.gotShell(got.shell ?? null);
      return got;
    };
    this.complete = new ComposeComplete(
      this.box,
      this.outRow,
      this.el,
      () => {
        const t = this.host.active();
        return t ? { origin: t.origin, sid: t.sessionId } : null;
      },
      (row, by) => void this.picked(row, by),
      ask,
    );
    this.outRow.append(this.attach.plus, this.shellMark, this.box, this.sendBtn, this.stopBtn);
    this.noteEl = el("div", s.composerNote);
    col.append(this.queueRow.el, this.attach.row, this.outRow, this.noteEl);
    this.el.append(col);
    this.outbox.onChange(() => this.paint());
    this.outbox.onSettled((origin, o, end) => this.settled(pendingKey(origin, o.sid), o, end));
    this.outbox.onWithdrawn((origin, o, w) => this.withdrawn(origin, o, w));
    this.outbox.start();
    // 构造里不画：宿主那一头（标签页栏）此刻可能还没建好，第一次画由宿主叫 `render()`（同会话头 · 答题块）。
  }

  /** 当前标签页换了 / 它的脸变了（宿主跟着标签页栏一起叫）。 */
  render(): void {
    const t = this.host.active();
    const key = t ? pendingKey(t.origin, t.sessionId) : null;
    if (key !== this.key) {
      if (this.key !== null) this.drafts.set(this.key, this.composed());
      this.key = key;
      this.shell = null;
      this.shellAsk++;
      this.shellMark.style.display = "none";
      this.queue = null;
      this.queueOf = null;
      this.note = null;
      this.sending = false;
      this.saying = null;
      this.stopping = false;
      this.flipAt = null;
      this.flipAsk++;
      this.complete.close();
      this.box.value = key === null ? "" : (this.drafts.get(key) ?? "");
      this.onInput();
      // 草稿以前缀开头的，照回包进模式。
      if (this.box.value !== "") void this.complete.update();
      if (t) {
        this.watch(t.origin);
        void this.readQueue();
      } else this.unwatch();
    }
    this.paint();
  }

  /**
   * 一台的状态成品来了（宿主跟着机器条一起交）：离线 ⇒ 记下连接层那句离线，名单照手上那一份淡着画；连着 ⇒ 拿掉。
   * 待发那几行此刻怎么说由本机后端照它的机器状态写进成品（`heldSaid` · `withdrawHeld`），这里不另挑。
   */
  machineChanged(origin: string, m: { readonly offline: boolean; readonly offlineSaid: string }): void {
    const now = m.offline ? m.offlineSaid : undefined;
    if (this.offline.get(origin) === now) return;
    if (now === undefined) this.offline.delete(origin);
    else this.offline.set(origin, now);
    if (this.host.active()?.origin === origin) this.paint();
  }

  /** 宿主交来的拖放落点（主区：消息流 ＋ 这个框）：拖进来的文件进这一排、焦点进框。收件只这一处，入口只决定落点。 */
  takeDrops(zone: HTMLElement): void {
    this.attach.dropOn(zone, () => this.focus());
  }

  /** 打断这一轮（快捷键「打断这一轮」，同 ■）：一轮在跑（脸上 `can.stop`）才交，框里有没有字都一样。 */
  stopTurn(): void {
    void this.stop(true);
  }

  /** 焦点进框、光标放到末尾（草稿原样；框收着 · 说不了 ⇒ 不进、回 `false`）。 */
  focus(): boolean {
    if (this.el.hidden || this.box.disabled) return false;
    this.box.focus();
    const end = this.box.value.length;
    this.box.setSelectionRange(end, end);
    return true;
  }

  /** 此刻说不了的那一句（脸上 `can.say` 的 `why`）；说得了 · 还没收到脸（框收着）⇒ `null`。 */
  private sayNo(): string | null {
    const say = this.host.active()?.face?.can.say;
    return say?.can === "no" ? say.why : null;
  }

  /** 此刻那条会话的附件草稿（没有 ⇒ 现建）。 */
  private attachDraft(): AttachDraft | null {
    const t = this.host.active();
    if (!t || this.key === null) return null;
    let d = this.attachDrafts.get(this.key);
    if (d === undefined) {
      const mine = (d = new AttachDraft(t.sessionId, this.reads.io(t.origin), () => {
        if (this.attachDraft() === mine) this.paint();
      }));
      this.attachDrafts.set(this.key, d);
    }
    return d;
  }

  /** 那台断着时的那一句（连接层写好的离线那一句）。 */
  private offlineLine(): string {
    const t = this.host.active();
    return t ? (offlineSaid(t.origin) ?? machineName(t.origin)) : "";
  }

  /** 发框里那一句：已结束能恢复的先恢复（落后台）；再交进那条会话的队（经待发）。 */
  private async send(): Promise<void> {
    const t = this.host.active();
    if (!t || this.sending || this.sayNo() !== null) return;
    const text = this.composed();
    const draft = this.attachDraft();
    // shell 模式里附件不随这一句交。
    const chips = this.shell === null && draft !== null && draft.chips().length > 0;
    // 空不空看框里的字（模式里只有前缀不算一句）。
    if (this.box.value.trim() === "" && !chips) return;
    if (chips && draft.blocker(this.offlineLine()) !== null) return;
    const key = this.key;
    this.sending = true;
    this.paint();
    if (!isLive(t.face) && canResume(t.face) && !(await this.host.resume(t.sessionId))) {
      if (key === this.key) this.sending = false;
      this.paint();
      return;
    }
    // 全落好了才有编号（本机后端那一排）；还有没落好的 ⇒ 不送，照那一排的 blocker 画。
    const ids = chips ? await draft.ids() : [];
    if (ids === null) {
      if (key === this.key) this.sending = false;
      this.paint();
      return;
    }
    this.saying = text;
    const end = await this.outbox.say(t.origin, t.sessionId, text, ids);
    // 回包常先于推来的那条结局到：照同一个结局当场清框（不留 ➤ 已解开、框里还是那一句的窗口：再按会另铸编号、送两遍）；结局后到时再清一次无害。
    if (key !== null && (end.at === "receipt" || end.at === "sent" || end.at === "unclear")) this.settled(key, { id: "", sid: t.sessionId, text, carried: ids.length > 0 }, end, false);
    // 那一句先有了结局（名单说已送 · 撤成了）⇒ ➤ 已解开、可能已在交下一句：不动它。
    if (key !== this.key || this.saying !== text) return;
    this.sending = false;
    this.saying = null;
    // 本机后端拒了（那一句没进待发）⇒ 字留着，框下写那一句。没回执 ⇒ 字留着，那一排那一行照成品说（接上重交）；有结局的由 [settled] 说。
    if (end.at === "failed") this.showNote({ text: end.said, detail: end.detail });
    else this.paint();
  }

  /** 此刻是 ■ 不是 ➤：一轮在跑（脸上 `can.stop`）、不在 shell 模式、框里没字、也没附件（同手机）。 */
  private showsStop(t: Tab): boolean {
    const draft = this.attachDraft();
    return canStop(t.face) && this.shell === null && this.box.value.trim() === "" && (draft === null || draft.chips().length === 0);
  }

  /** ■：交 `session-interrupt`；送到了 · 不知道 ⇒ 不说（看记录）；那台拒了 · 没送成 ⇒ 写那台那一句。 */
  private async stop(anyDraft = false): Promise<void> {
    const t = this.host.active();
    if (!t || this.stopping || !(anyDraft ? canStop(t.face) : this.showsStop(t))) return;
    const key = this.key;
    this.stopping = true;
    this.paint();
    let note: Note | null = null;
    try {
      const sent = await this.interrupt(t.origin, t.sessionId);
      if (sent.result === "refused") note = { text: sent.said };
    } catch (e) {
      note = { text: saidOf(e), detail: detailOf(e) };
    }
    if (key !== this.key) return;
    this.stopping = false;
    if (note !== null) this.showNote(note);
    else this.paint();
  }

  /**
   * 一句有了结局（头一次交 · 接上重交的都到这里）：是此刻对着的那条会话 ⇒ 回执到了 · 名单说已送：清框（框里还是那一句）与附件、清掉框下那一行、解开 ➤，只有回执才重问名单；
   * 那台拒了 ⇒ 字留着；那一句留在那一排那一行说（标失败，可撤可重交），框下不另写。编辑已发的那一句由编辑框说，这里不管。
   * `reread` 假 ⇒ 不重问名单（`say` 回包先到那一下：同一个回执推来那条结局时再问，只问一次）。
   */
  private settled(key: string, o: Ended, end: Settle, reread = true): void {
    if (o.rewindTo !== undefined) return;
    // 那台说已送进会话（名单的 `sent` · 撤的那一问没撤成）同回执到了：清框 · 清附件（这一句带着附件才清：shell 模式那一句不带，那一排留着）；名单已在手上，不再重问。
    // 送没送进说不清（那一句留在框上那一排照实说）也清：框里不再留同一句，免得再按一下另铸编号、可能送两遍（同手机：交出去就离开框）。
    const landed = end.at === "receipt" || end.at === "sent" || end.at === "unclear";
    const carried = o.carried;
    if (key !== this.key) {
      if (landed && this.drafts.get(key) === o.text) this.drafts.delete(key);
      if (landed && carried) this.attachDrafts.get(key)?.clear();
      return;
    }
    if (!landed) return;
    this.unlockSend(key, o);
    if (this.composed() === o.text) {
      this.box.value = "";
      this.drafts.delete(key);
      this.setShell(null);
    }
    if (carried) this.attachDrafts.get(key)?.clear();
    // 那一句此刻什么样只在框上那一排说（照那台的名单）；回执那一句不写到框下 —— 它说的是落盘那一刻，送到之后就是假话。
    this.showNote(null);
    if (end.at === "receipt" && reread) void this.readQueue();
  }

  /** 撤待发里那一句：交本机后端那张桌子（见 [`Outbox.withdraw`]），结局由 [withdrawn] 说；那一问没到桌子 ⇒ 框下写那一句。 */
  private withdraw(id: string): void {
    const t = this.host.active();
    if (!t) return;
    const key = this.key;
    void this.outbox.withdraw(t.origin, t.sessionId, id).then((w) => {
      if (w?.at === "failed" && key === this.key) this.showNote({ text: w.said, detail: w.detail });
    });
  }

  /**
   * 撤一句有了结局（点了撤的 · 那台接上接着问的，不论此刻对着哪条会话）：撤成了（或那台拒过的）⇒ 字回到那条会话的输入框；
   * 没撤成（在送 · 送过）⇒ 当送进去了、字不回框，框下写撤回包里那台那一句；那一问没答复 ⇒ 字不回框，框下写那一问回来的那一句。
   * 编辑已发的那一句字留在编辑草稿，不回输入框；撤成了而草稿已不在 ⇒ 回输入框。
   */
  private withdrawn(origin: Machine, o: Ended, w: Withdrawn): void {
    const key = pendingKey(origin, o.sid);
    if (w.at === "lost") {
      if (key === this.key) this.showNote({ text: w.said, detail: w.detail });
      return;
    }
    if (w.queue !== null) this.gotQueue(origin, o.sid, w.queue);
    if (w.at === "in" && key === this.key) this.showNote({ text: w.said });
    // 编辑那一句的字留在它的编辑草稿；草稿已不在（回执先到、照它删了）⇒ 回输入框，不丢（同手机）。
    if (w.at === "back") {
      this.unlockSend(key, o);
      if (o.rewindTo === undefined || !hasEditDraft({ origin, sid: o.sid, id: o.rewindTo })) this.recall(o.text, key);
    }
    this.paint();
  }

  /** 交着的那一句有了结局（送进去了 · 撤成了）⇒ ➤ 解开，不等它那一问回来；别的句子的结局不动它。 */
  private unlockSend(key: string, o: Ended): void {
    if (key === this.key && o.rewindTo === undefined && this.saying === o.text) {
      this.sending = false;
      this.saying = null;
    }
  }

  /** 撤名单里那一条，照回的整份名单画；撤成了 ⇒ 字回到输入框（`recall`，编辑已发的那一句没有）；没成 ⇒ 写那台那一句。 */
  private async cancelQueued(id: string, recall: string | null): Promise<void> {
    const t = this.host.active();
    if (!t) return;
    const key = pendingKey(t.origin, t.sessionId);
    try {
      const r = await this.reads.cancel(t.origin, t.sessionId, id);
      if (r.cancelled && recall !== null && key === this.key) this.recall(recall);
      this.gotQueue(t.origin, t.sessionId, r.queue);
      if (!r.cancelled && key === this.key) this.showNote({ text: r.said });
    } catch (e) {
      this.showNote({ text: saidOf(e), detail: detailOf(e) });
    }
  }

  /**
   * 撤回的那一句回到输入框：框空 ⇒ 就是它；框里已是它 ⇒ 不动；框里有别的字 ⇒ 另起一行接在后面，不丢字。
   * 是别的会话的（答复回来时已切走）⇒ 照同一条接进那条会话的草稿。
   */
  private recall(text: string, key: string | null = this.key): void {
    const here = key === this.key;
    // 模式里框空 ⇒ 当框是空的（只剩前缀不算字）。
    const now = here ? (this.box.value === "" ? "" : this.composed()) : key === null ? "" : (this.drafts.get(key) ?? "");
    if (now === text || key === null) return;
    const next = now === "" ? text : `${now}\n${text}`;
    if (!here) {
      this.drafts.set(key, next);
      return;
    }
    // 整句（连前缀）放回框里、出模式，再照回包定进不进。
    this.box.value = next;
    this.setShell(null);
    void this.complete.update();
  }

  /**
   * 重问名单：只认最后问的那一次、且问出去之后手上的名单没换过（那台推来的 · 撤回来的）—— 别的答复都可能是更早那一刻读的
   * （几问同时在飞 · 问与推走两条路，跨台时先后不定），拿它盖掉新的，送到摘掉的那一条就又回到那一排、再也没人撤。
   */
  private async readQueue(): Promise<void> {
    const t = this.host.active();
    if (!t) return;
    const ask = ++this.askSeq;
    const gen = this.listGen;
    let q: QueueList;
    try {
      q = await this.reads.read(t.origin, t.sessionId);
    } catch {
      // 断着 · 那台没有这一条：照旧画手上那一份。
      return;
    }
    // 晚到的答复不画，`sent` 照交：送过的不会变回没送。
    if (ask === this.askSeq && gen === this.listGen) this.gotQueue(t.origin, t.sessionId, q);
    else this.outbox.listed(t.origin, t.sessionId, q, true);
  }

  /** 那条会话的一份名单（推来的 · 重问的 · 撤回包里的）：`sent` 交待发（送进去了的离开待发）；是此刻对着的那条 ⇒ 照它画。 */
  private gotQueue(origin: Machine, sid: string, q: QueueList): void {
    this.outbox.listed(origin, sid, q);
    const key = pendingKey(origin, sid);
    if (key !== this.key) return;
    this.listGen += 1;
    this.queue = q;
    this.queueOf = key;
    this.paint();
  }

  private watch(origin: Machine): void {
    if (this.watching?.origin === origin) return;
    this.unwatch();
    this.watching = { origin, stop: this.reads.watch(origin, (m) => this.queueMoved(origin, m)) };
  }

  private unwatch(): void {
    this.watching?.stop();
    this.watching = null;
  }

  private queueMoved(origin: Machine, m: QueueMoved): void {
    const t = this.host.active();
    if (!t || t.origin !== origin) return;
    // 同一帧里别的会话的名单也把 `sent` 交待发（那几条会话的待发不等打开才收）。
    for (const [sid, q] of m.got) if (sid !== t.sessionId) this.outbox.listed(origin, sid, q);
    const got = m.got.get(t.sessionId);
    if (got !== undefined) this.gotQueue(origin, t.sessionId, got);
    else if (m.all || m.ask.includes(t.sessionId)) void this.readQueue();
  }

  private showNote(note: Note | null): void {
    this.note = note;
    this.paint();
  }

  /**
   * ↑ 翻自己发过的：框空（或光标在第一行开头）时 ↑ ⇒ 这条会话自己上一句的原文、再 ↑ 更早、↓ 回来，翻到底回到原草稿；一改字就脱离。
   * 哪几句是这条会话的人说的：那一轮开头那一句（轮次刻度那一份 `history-turns` 成品的 `uuid` · `line`）；原文照「编辑已发那一句」同一份
   * 后端成品取（那一行的记录 `who.text`，经这个标签页的 `fullRecord`），不另存一份。
   */
  private async flip(dir: -1 | 1): Promise<void> {
    const t = this.host.active();
    if (!t) return;
    const turns = t.turnFold.all;
    const at = this.flipAt;
    const ask = ++this.flipAsk;
    for (let i = (at?.turn ?? turns.length) + dir; i >= 0 && i < turns.length; i += dir) {
      const row = turns[i];
      let text: string | null = null;
      try {
        const rec = await t.fullRecord({ id: row.uuid, seq: row.line });
        text = rec !== null && rec.t === "said" && rec.human && rec.who.text !== "" ? rec.who.text : null;
      } catch {
        text = null; // 那一行取不回：跳过它，接着往下翻
      }
      if (ask !== this.flipAsk || this.host.active() !== t) return;
      if (text === null) continue;
      // 翻看先出模式（翻之前的草稿连前缀记下）；填进来的字以前缀开头的，照回包再进。
      this.flipAt = { turn: i, draft: at?.draft ?? this.composed(), shown: text };
      this.shell = null;
      this.fill(text);
      this.setShell(null);
      void this.complete.update();
      return;
    }
    // ↓ 翻过最近那一句 ⇒ 回到原草稿；↑ 到头 ⇒ 停在那一句。
    if (dir === 1 && at !== null) {
      this.flipAt = null;
      this.shell = null;
      this.fill(at.draft);
      this.setShell(null);
      void this.complete.update();
    }
  }

  /**
   * 补全列表里选中了一行：填进框（光标在末尾）；按 Enter 的照那一行的 `enter`（后端判好）：要参数的只填、停住等补；
   * 填了就发；先确认的先问一句（确认了才发）。
   */
  private async picked(row: ComposeRow, by: "tab" | "enter"): Promise<void> {
    this.fill(row.fill);
    if (by === "tab" || row.enter === "fill") return;
    if (row.enter === "confirm" && !(await this.confirm({ title: `/${row.name}`, body: row.text ?? undefined, action: this.sendLabel }))) return;
    await this.send();
  }

  /** 翻看填进框：光标在末尾（接着 ↑ / ↓ 照样翻）。 */
  private fill(text: string): void {
    this.box.value = text;
    this.box.setSelectionRange(text.length, text.length);
    this.onInput();
  }

  private onKey(ev: KeyboardEvent): void {
    if (ev.isComposing || ev.keyCode === 229) return; // 组字中的键归输入法
    const bare = !ev.shiftKey && !ev.ctrlKey && !ev.altKey && !ev.metaKey;
    // shell 模式里：框空时退格 ⇒ 出模式；Shift+Enter 不换行。
    if (this.shell !== null) {
      if (bare && ev.key === "Backspace" && this.box.value === "") {
        ev.preventDefault();
        this.setShell(null);
        return;
      }
      if (ev.key === "Enter" && ev.shiftKey) {
        ev.preventDefault();
        return;
      }
    }
    // 补全列表开着：↑↓ · Tab · Enter 归列表（先于翻看与发送）。
    if (this.complete.key(ev)) return;
    if (bare && (ev.key === "ArrowUp" || ev.key === "ArrowDown")) {
      const up = ev.key === "ArrowUp";
      const atTop = this.box.value === "" || (this.box.selectionStart === 0 && this.box.selectionEnd === 0);
      if (this.flipAt !== null || (up && atTop)) {
        ev.preventDefault();
        void this.flip(up ? -1 : 1);
      }
      return;
    }
    if (ev.key === "Enter" && !ev.shiftKey && !ev.ctrlKey && !ev.altKey && !ev.metaKey) {
      ev.preventDefault();
      // 按住 Enter 进框：后面的自动重复不算「发」（不把恢复出来的草稿发出去）。
      if (!ev.repeat) void this.send();
    }
  }

  private onInput(): void {
    // 翻看着、字被改了 ⇒ 脱离翻看（改过的就是新草稿）。
    if (this.flipAt !== null && this.composed() !== this.flipAt.shown) this.flipAt = null;
    if (this.key !== null) this.drafts.set(this.key, this.composed());
    const lines = this.box.value.split("\n").length;
    this.box.rows = Math.min(MAX_ROWS, Math.max(1, lines));
    const t = this.host.active();
    if (t !== null) this.paintSendOrStop(t);
    this.measure();
  }

  private paint(): void {
    const t = this.host.active();
    // 还没收到这条会话的脸 ⇒ 不知道能不能说，框先收着（同状态点：不画）。
    const say = t?.face?.can.say;
    this.el.hidden = t === null || say === undefined;
    if (t === null || say === undefined) {
      this.paintTail(null, []);
      this.measure();
      return;
    }
    const no = this.sayNo();
    this.box.disabled = no !== null;
    // 占位就是那台写好的那一句：说得了 ⇒ `hint`（发消息 · 已结束会先恢复 · 连上后送；shell 模式里换成那台写的那一句）；说不了 ⇒ `why`。
    this.box.placeholder = say.can === "yes" ? (this.shell?.hint ?? say.hint) : say.why;
    // 悬停提示：shell 模式里 Shift+Enter 不换行，按键那一句不成立 ⇒ 换成那台写的那一句（同占位）。
    // 变了才写：kit 的悬停提示一见 title 被写就接管一次（挪进 `data-kit-title`）。
    const keys = copyText("composer.input.keysHint");
    const tip = say.can === "yes" ? (this.shell?.hint ?? keys) : keys;
    if (tip !== this.tip) this.box.title = this.tip = tip;
    // shell 模式里那一句不带附件：➤ 不受附件那一排卡。
    setDisabled(this.sendBtn, no ?? (this.shell === null ? this.attachDraft()?.blocker(this.offlineLine()) : null) ?? null);
    setBusy(this.sendBtn, this.sending ? this.sendLabel : null);
    this.paintSendOrStop(t);
    this.attach.paint();
    const list = this.queueOf === this.key ? this.queue : null;
    const pending = this.pendingLines(t.origin, t.sessionId);
    this.queueRow.paint(list, pending, this.offline.has(t.origin));
    // 末尾那一串另带回执先到、名单还没见过的那几句（照回执那一句；它们已在那台的队里，撤照名单那一条，不进上方那一排）。
    const landed = this.outbox.landedOf(t.origin, t.sessionId).map((x): PendingLine => ({ id: x.id, text: x.text, said: x.said, held: false, refused: false }));
    this.paintTail(t.stream.pendingElement, queueLines(list, [...pending, ...landed]));
    // 说不了时框里那一句占位就是那台写的出路；去终端只有会话头「终端」那一颗，框旁不另放。
    const parts: HTMLElement[] = [];
    if (this.note) {
      parts.push(el("span", s.composerNoteError, this.note.text));
      const copy = copyDetailButton(this.note.text, this.note.detail ?? "");
      if (copy) parts.push(copy);
    }
    this.noteEl.replaceChildren(...parts);
    this.measure();
  }

  /** 那条会话的待发那几行：照本机后端写好的成品行（那一句 · 色调），淡着 ＝ `faint`，错误色 ＝ `refused`；这里不挑字。 */
  private pendingLines(origin: Machine, sid: string): PendingLine[] {
    return this.outbox.of(origin, sid).map((o) => ({ id: o.id, text: o.text, said: o.said, held: o.tone === "faint", refused: o.tone === "refused", withdrawable: o.withdrawable }));
  }

  /**
   * 消息流末尾那一串画进此刻标签页流尾巴上待发那一块；换了一块（切会话）⇒ 上一块收空。
   */
  private paintTail(host: HTMLElement | null, lines: QueueLine[]): void {
    if (this.tailHost !== null && this.tailHost !== host) paintPendingTail(this.tailHost, []);
    this.tailHost = host;
    if (host !== null) paintPendingTail(host, lines);
  }

  /** ➤ 与 ■ 二选一（打字 · 删字时也跟着换，不等整份重画）。 */
  private paintSendOrStop(t: Tab): void {
    const stop = this.showsStop(t);
    this.sendBtn.style.display = stop ? "none" : "";
    this.stopBtn.style.display = stop ? "" : "none";
    setBusy(this.stopBtn, this.stopping ? this.stopLabel : null);
  }

  /** 交出去的那一句（存草稿 · 比对回执也用它）：shell 模式里是「前缀 ＋ 框里的字」。 */
  private composed(): string {
    return (this.shell?.prefix ?? "") + this.box.value;
  }

  /** 回包里的 `shell`：进模式 ⇒ 框里开头那个前缀拿掉（字已改得不以它开头 ⇒ 不进）；回包不带、此刻在模式里 ⇒ 前缀放回框里、出模式。 */
  private gotShell(got: ShellMode | null): void {
    if (got === null) {
      if (this.shell === null) return;
      this.box.value = this.composed();
      return this.setShell(null);
    }
    if (this.shell === null) {
      if (!this.box.value.startsWith(got.prefix)) return;
      const at = Math.max(0, this.box.selectionStart - got.prefix.length);
      this.box.value = this.box.value.slice(got.prefix.length);
      this.box.setSelectionRange(at, at);
    }
    this.setShell(got);
  }

  /** 进 · 出 shell 模式：标 · 占位 · ［＋］· ➤ 跟着重画，草稿照交出去的那一句记。 */
  private setShell(next: ShellMode | null): void {
    this.shell = next;
    this.shellMark.textContent = next?.mark ?? "";
    this.shellMark.style.display = next === null ? "none" : "";
    this.onInput();
    this.paint();
  }

  /** 量自己多高、交宿主（变了才交）。 */
  private measure(): void {
    const h = this.el.hidden ? 0 : this.el.offsetHeight;
    if (h === this.lastRoom) return;
    this.lastRoom = h;
    this.host.room?.(h);
  }
}
