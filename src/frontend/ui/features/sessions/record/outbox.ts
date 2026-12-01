/**
 * **待发**：说出去、会话那台还没回执的那几句。本机后端那张待发桌子管（`control/sessions/record/outbox_desk.rs`：铸编号 · 问那台 · 落盘 ·
 * 那台接上照原编号重交 · 撤 · 那一行怎么说都在那里，判法调 `face_core::outbox`）；这里整个主窗口一份，只做两件事：
 *
 * - 照成品画：订本机后端的 `changed {outbox}`（一条会话一份 `OutboxShown`，[of] 那一排 · [landedOf] 回执先到的那几句 · [editHeld] · [editUnclear] 编辑框那两张单子）；
 *   手上没有那一条 ⇒ 问一次 `outbox-view`。
 * - 交命令：[say] · [withdraw] 回本机后端回的那一个结局；[listed] 只交名单里的编号；成品里比手上认到的号新的结局（`ends`），一条交 [onSettled] · [onWithdrawn]
 *   订的那几处一次，交完 `outbox-ack`。
 *
 * 起来那一下（[start]）还迁一次旧版本地存储里的待发（`outbox-adopt`，收下了才删；升级迁移，5.4.0 删这一路）。
 */
import type { Machine } from "../../../ipc/origin";
import type { OutboxEnd } from "../../../generated/sessions/OutboxEnd";
import type { OutboxLanded } from "../../../generated/sessions/OutboxLanded";
import type { OutboxNote } from "../../../generated/sessions/OutboxNote";
import type { OutboxNoteAt } from "../../../generated/sessions/OutboxNoteAt";
import type { OutboxRow } from "../../../generated/sessions/OutboxRow";
import type { OutboxShown } from "../../../generated/sessions/OutboxShown";
import type { OutboxWithdrawn } from "../../../generated/sessions/OutboxWithdrawn";
import type { QueueList } from "../../../generated/sessions/QueueList";
import type { Rewind } from "../../../generated/sessions/Rewind";
import { refusalIn } from "../../../ipc/chan-caller";
import { detailOf, saidOf } from "../../../kit/detail";
import { CHANNEL_OUTBOX, dropLegacyPending, legacyPending, pendingKey, type OutboxIo, type OutboxMoved } from "./session-queue";

/** 说一句的结局（成品里那一条）：回执到了 · 那台说已送进 · 那台拒了 · 送没送进说不清。 */
export type Settle = Extract<OutboxNoteAt, { at: "receipt" | "sent" | "refused" | "unclear" }>;

/**
 * 撤一句的结局：撤成了 ⇒ `back`（字回框；拒过的不问那台，`queue` 为 `null`）；没撤成（在送 · 送过）⇒ `in`，`said` 是撤回包里那台写好的那一句；
 * 没答复 · 说不清的那一句本地拿掉 ⇒ `lost`，`said` 是那一句。
 */
export type Withdrawn = { at: "back"; queue: QueueList | null } | { at: "in"; said: string; queue: QueueList } | { at: "lost"; said: string; detail: string };

/** 一条结局说的是哪一句：编号 · 会话 · 字 · 编辑的是哪一句（普通的一句 ⇒ 不在）· 带没带附件。 */
export interface Ended {
  id: string;
  sid: string;
  text: string;
  rewindTo?: string;
  carried: boolean;
}

/** 交命令本身没成：本机后端拒了（那一句没进待发 · 撤的那一问没到桌子）⇒ 那一句与原话。 */
export type Failed = { at: "failed"; said: string; detail: string };

export class Outbox {
  /** 各会话此刻的成品（键 ＝ 那台 ＋ 会话）。 */
  private readonly shown = new Map<string, OutboxShown>();
  /** 各会话交到了第几号结局（含）。 */
  private readonly handed = new Map<string, number>();
  /** 问过 `outbox-view`、还没回来的那几条。 */
  private readonly viewing = new Set<string>();
  /** 各会话推来过几份成品（`outbox-view` 的答复只在问出去之后没再推过时才算数）。 */
  private readonly pushes = new Map<string, number>();
  private started = false;
  private readonly subs = new Set<() => void>();
  private readonly settledSubs = new Set<(origin: Machine, o: Ended, end: Settle) => void>();
  private readonly withdrawnSubs = new Set<(origin: Machine, o: Ended, w: Withdrawn) => void>();

  constructor(private readonly io: OutboxIo = CHANNEL_OUTBOX) {}

  /** 订成品、迁一次旧格（只头一回起作用；输入框 · 编辑框建的时候各叫一次）。 */
  start(): void {
    if (this.started) return;
    this.started = true;
    this.io.watch((m) => this.moved(m));
    void this.adopt();
  }

  /** 那条会话输入框上方那一排（先交的在前；成品写好的那一句 · 色调 · 撤不撤得回）。手上没有 ⇒ 空，问一次。 */
  of(origin: Machine, sid: string): readonly OutboxRow[] {
    return this.shownOf(origin, sid)?.rows ?? [];
  }

  /** 回执到了、那台名单里还没见过的那几句（消息流末尾照回执那一句接着画）。 */
  landedOf(origin: Machine, sid: string): readonly OutboxLanded[] {
    return this.shownOf(origin, sid)?.landed ?? [];
  }

  /** 编辑 [to] 那一句的上一版还撤着：编辑框的［回退并发送］灰着。 */
  editHeld(origin: Machine, sid: string, to: string): boolean {
    return this.shownOf(origin, sid)?.editHeld.includes(to) === true;
  }

  /** 编辑 [to] 那一句的上一版送没送进说不清：编辑框的［回退并发送］灰着。 */
  editUnclear(origin: Machine, sid: string, to: string): boolean {
    return this.shownOf(origin, sid)?.editUnclear.includes(to) === true;
  }

  /** 成品变了叫一声；回的函数退订。 */
  onChange(fn: () => void): () => void {
    this.subs.add(fn);
    return () => this.subs.delete(fn);
  }

  /** 说一句有了结局（成品里新的那一条，一条只叫一次）；回的函数退订。 */
  onSettled(fn: (origin: Machine, o: Ended, end: Settle) => void): () => void {
    this.settledSubs.add(fn);
    return () => this.settledSubs.delete(fn);
  }

  /** 撤一句有了结局（同上）；回的函数退订。 */
  onWithdrawn(fn: (origin: Machine, o: Ended, w: Withdrawn) => void): () => void {
    this.withdrawnSubs.add(fn);
    return () => this.withdrawnSubs.delete(fn);
  }

  /**
   * 说一句（`outbox-say`）：回本机后端回的那一个结局。本机后端拒了 ⇒ `failed`；那一问没答复 ⇒ `none`（那一句在不在待发里看成品，不说成失败）。
   * 编辑已发的那一句带 `rewind`。
   */
  async say(origin: Machine, sid: string, text: string, attachments: readonly string[], rewind?: Rewind): Promise<OutboxEnd | Failed> {
    try {
      return await this.io.say({
        machine: origin,
        sid,
        text,
        ...(attachments.length > 0 ? { attachments: [...attachments] } : {}),
        ...(rewind !== undefined ? { rewind } : {}),
      });
    } catch (e) {
      return refusalIn(e) !== null ? { at: "failed", said: saidOf(e), detail: detailOf(e) } : { at: "none", said: saidOf(e) };
    }
  }

  /**
   * 撤待发里那一句（`outbox-withdraw`）：回本机后端回的那一个；本机后端拒了（那一问没进桌子）⇒ `failed`；
   * 没答复 ⇒ `null`（桌子可能还在问那台，结局照成品里那一条到，这里不说成失败）。
   */
  async withdraw(origin: Machine, sid: string, id: string): Promise<OutboxWithdrawn | Failed | null> {
    try {
      return await this.io.withdraw({ machine: origin, sid, id });
    } catch (e) {
      return refusalIn(e) !== null ? { at: "failed", said: saidOf(e), detail: detailOf(e) } : null;
    }
  }

  /**
   * 那条会话的一份名单到了（推来的 · 读回的 · 撤回包里的）：只交编号（`sent` · 队里那几条，`outbox-listed`）。`late` ⇒ 晚到的那一份，只交 `sent`
   * （送过的不会变回没送；队里那几条可能已不在）。手上那条成品一句待发 · 回执先到的都没有 ⇒ 不交。
   */
  listed(origin: Machine, sid: string, q: QueueList, late = false): void {
    // 不看手上那份成品有没有待发：它可能还没收到刚说那一句的推送，跳过了 `sent` 就交不到桌子。
    if (q.sent.length === 0 && (late || q.items.length === 0)) return;
    this.io.listed({ machine: origin, sid, sent: [...q.sent], queued: late ? [] : q.items.map((it) => it.id) }).catch((e: unknown) => console.warn("[outbox] outbox-listed 没交成：", e));
  }

  private shownOf(origin: Machine, sid: string): OutboxShown | undefined {
    const s = this.shown.get(pendingKey(origin, sid));
    if (s === undefined) this.view(origin, sid);
    return s;
  }

  private view(origin: Machine, sid: string): void {
    const key = pendingKey(origin, sid);
    if (this.viewing.has(key)) return;
    this.viewing.add(key);
    const before = this.pushes.get(key) ?? 0;
    this.io.view({ machine: origin, sid }).then(
      (s) => {
        this.viewing.delete(key);
        // 问出去之后推来过新的 ⇒ 这一份可能是更早那一刻的，不拿它盖掉新的。
        if ((this.pushes.get(key) ?? 0) === before) this.take(s);
      },
      // 没问成 ⇒ 记着问过（不跟着每次重画再问）；本机后端的订阅再起来（`all`）时清掉、再问。
      (e: unknown) => console.warn("[outbox] outbox-view 没问成：", e),
    );
  }

  private moved(m: OutboxMoved): void {
    if (m.all) this.viewing.clear();
    for (const s of m.got.values()) {
      const key = pendingKey(s.machine, s.sid);
      this.pushes.set(key, (this.pushes.get(key) ?? 0) + 1);
      this.take(s);
    }
    const known = [...this.shown.values()];
    for (const s of known) if (m.all || m.ask.includes(s.sid)) this.view(s.machine, s.sid);
  }

  /** 一份成品到了：换上、叫一声；新的结局各交一次，交完认。 */
  private take(s: OutboxShown): void {
    const key = pendingKey(s.machine, s.sid);
    this.shown.set(key, s);
    this.ring();
    let upto = this.handed.get(key) ?? -Infinity;
    // 成品里的号全比认到的小 ⇒ 本机后端重启过（号从它起来那一刻重数，认过的那几条已不在它手上）：照新号重认。
    //   没重启时，认过 · 还没丢的那几条最大那一号正是认到的那一号，不会全比它小。
    if (s.ends.length > 0 && s.ends.every((n) => n.n < upto)) upto = -Infinity;
    const fresh = s.ends.filter((n) => n.n > upto);
    if (fresh.length === 0) return;
    const top = Math.max(...fresh.map((n) => n.n));
    this.handed.set(key, top);
    for (const n of fresh) this.hand(s.machine, s.sid, n);
    this.io.ack({ machine: s.machine, sid: s.sid, upto: top }).catch((e: unknown) => console.warn("[outbox] outbox-ack 没交成：", e));
  }

  private hand(origin: Machine, sid: string, n: OutboxNote): void {
    const o: Ended = { id: n.id, sid, text: n.text, ...(n.rewindTo !== undefined ? { rewindTo: n.rewindTo } : {}), carried: n.carried };
    const w = n.what;
    switch (w.at) {
      case "receipt":
      case "sent":
      case "refused":
      case "unclear":
        for (const f of this.settledSubs) f(origin, o, w);
        return;
      case "back":
        return this.withdrawnTo(origin, o, { at: "back", queue: w.queue ?? null });
      case "in":
        return this.withdrawnTo(origin, o, { at: "in", said: w.said, queue: w.queue });
      case "lost":
        return this.withdrawnTo(origin, o, { at: "lost", said: w.said, detail: w.detail });
    }
  }

  private withdrawnTo(origin: Machine, o: Ended, w: Withdrawn): void {
    for (const f of this.withdrawnSubs) f(origin, o, w);
  }

  /** 迁一次：旧格还在 ⇒ 原样交 `outbox-adopt`，收下了才删；交不成 ⇒ 留着下回再交。 */
  private async adopt(): Promise<void> {
    const pending = legacyPending();
    if (pending === null) return;
    try {
      await this.io.adopt({ pending });
      dropLegacyPending();
    } catch (e) {
      console.warn("[outbox] 旧版待发没交成，下回起来再交：", e);
    }
  }

  private ring(): void {
    for (const f of this.subs) f();
  }
}

/** 主窗口那一份（输入框 · 编辑已发的一句都用它）。 */
export const outbox = new Outbox();
