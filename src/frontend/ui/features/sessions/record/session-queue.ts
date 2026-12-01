/**
 * **往一条会话说一句 ＝ 投进那条会话的输入队**，这一端不直接投：交本机后端那张待发桌子（`outbox-*`，`control/sessions/record/outbox_desk.rs`），
 * 由它铸编号 · 问那台 · 落盘 · 接上照原编号重交；界面只订它推来的成品（`changed {outbox}`）、交那几条命令（[CHANNEL_OUTBOX]，`outbox.ts` 只经它碰桌子）。
 *
 * **队的名单只照会话那台那一份画**：那台推 `changed {session_queue, key: sid}` 带整份名单（`session-queue-read` 的回包），
 * 没带 ⇒ 重问；撤名单里那一条（`session-queue-cancel`）回撤完的整份。这一端不各自记队。
 */
import { pushedProducts } from "../../../changed-stream";
import { subscribeTopics } from "../../../events";
import { budgetWithin, callTyped } from "../../../ipc/chan-caller";
import { LOCAL, type Machine } from "../../../ipc/origin";
import type { QueueCancelled } from "../../../generated/sessions/QueueCancelled";
import type { QueueList } from "../../../generated/sessions/QueueList";
import type { RewindOptions } from "../../../generated/sessions/RewindOptions";
import type { OutboxAckReq } from "../../../generated/sessions/OutboxAckReq";
import type { OutboxAdoptReq } from "../../../generated/sessions/OutboxAdoptReq";
import type { OutboxAdopted } from "../../../generated/sessions/OutboxAdopted";
import type { OutboxEnd } from "../../../generated/sessions/OutboxEnd";
import type { OutboxListedReq } from "../../../generated/sessions/OutboxListedReq";
import type { OutboxSayReq } from "../../../generated/sessions/OutboxSayReq";
import type { OutboxShown } from "../../../generated/sessions/OutboxShown";
import type { OutboxViewReq } from "../../../generated/sessions/OutboxViewReq";
import type { OutboxWithdrawReq } from "../../../generated/sessions/OutboxWithdrawReq";
import type { OutboxWithdrawn } from "../../../generated/sessions/OutboxWithdrawn";
import { PUT_WAIT_MS } from "../../../generated/judgment-rules";
import { LS_KEYS, safeGetJson, safeSetJson } from "../../../local-storage";

/** 读一条会话此刻的名单（`session-queue-read`）。 */
export type QueueReadFn = (origin: Machine, sid: string) => Promise<QueueList>;
/** 撤一条（`session-queue-cancel`），回撤完的整份名单。 */
export type QueueCancelFn = (origin: Machine, sid: string, id: string) => Promise<QueueCancelled>;

/** 那台推来的一批 `changed {session_queue}`：带了名单的 ⇒ `got`；没带的 ⇒ `ask`（重问）；`all` ⇒ 期间可能漏了，看着的那几条都重问。 */
export interface QueueMoved {
  got: Map<string, QueueList>;
  ask: string[];
  all: boolean;
}

/** 订那台的 `changed {session_queue}`；回的函数退订。 */
export type QueueWatchFn = (origin: Machine, on: (m: QueueMoved) => void) => () => void;

/** 读名单 · 撤 · 待发那几条命令的期限。 */
const QUEUE_BUDGET_MS = 10_000;

export const CHANNEL_READ: QueueReadFn = (origin, sid) => callTyped(origin, "session-queue-read", { machine: LOCAL, sid }, budgetWithin(QUEUE_BUDGET_MS));

/** 编辑已发的一句、发送那一下问会话那台：退到 `to` 那一句之前给哪几项（`session-rewind-options`）。 */
export const CHANNEL_REWIND_OPTIONS = (origin: Machine, sid: string, to: string): Promise<RewindOptions> =>
  callTyped(origin, "session-rewind-options", { machine: LOCAL, sid, to }, budgetWithin(QUEUE_BUDGET_MS));

export const CHANNEL_CANCEL: QueueCancelFn = (origin, sid, id) =>
  callTyped(origin, "session-queue-cancel", { machine: LOCAL, sid, id }, budgetWithin(QUEUE_BUDGET_MS));

export const CHANNEL_WATCH: QueueWatchFn = (origin, on) => watchTopic(origin, "session_queue", on);

/** 订一台的一个带成品的主题（输入队 · 待发同一种拆法）：带体的 ⇒ `got`（键是会话）；没带的 ⇒ `ask`；`all` 照原样。 */
function watchTopic<B>(origin: Machine, topic: "session_queue" | "outbox", on: (m: { got: Map<string, B>; ask: string[]; all: boolean }) => void): () => void {
  let stop: (() => void) | null = null;
  let gone = false;
  void subscribeTopics([origin], [topic], (_o, changes) => {
    const c = changes.get(topic);
    if (c === undefined) return;
    const { got, ask, all } = pushedProducts(c, topic);
    const bodies = new Map<string, B>();
    for (const [k, v] of got) if (k !== null) bodies.set(k, v as B);
    on({ got: bodies, ask: ask.filter((k): k is string => k !== null), all });
  }).then(
    (s) => {
      if (gone) s();
      else stop = s;
    },
    (e: unknown) => console.warn(`[session-queue] 订不上 ${topic}：`, e),
  );
  return () => {
    gone = true;
    stop?.();
  };
}

/** 一条会话的输入框键（草稿 · 附件 · 待发成品都按它分）：那台 ＋ 会话。 */
export const pendingKey = (origin: Machine, sid: string): string => `${origin}\u0000${sid}`;

/** 本机后端推来的一批 `changed {outbox}`：带了成品的 ⇒ `got`（键是会话，那台在成品里）；没带的 ⇒ `ask`（会话；重问）；`all` ⇒ 期间可能漏了，手上的全重问。 */
export interface OutboxMoved {
  got: Map<string, OutboxShown>;
  ask: string[];
  all: boolean;
}

/** 待发那张桌子的几口（缺省 [CHANNEL_OUTBOX]；测试换成假的）。`machine` 一律是会话那台，命令都交本机后端。 */
export interface OutboxIo {
  say(req: OutboxSayReq): Promise<OutboxEnd>;
  withdraw(req: OutboxWithdrawReq): Promise<OutboxWithdrawn>;
  listed(req: OutboxListedReq): Promise<unknown>;
  ack(req: OutboxAckReq): Promise<unknown>;
  view(req: OutboxViewReq): Promise<OutboxShown>;
  adopt(req: OutboxAdoptReq): Promise<OutboxAdopted>;
  /** 订本机后端的 `changed {outbox}`；回的函数退订。 */
  watch(on: (m: OutboxMoved) => void): () => void;
}

/**
 * 说一句等多久：桌子交那台一次至多等契约的 `PUT_WAIT_MS`（那一句正在飞 ⇒ 先等它那一问），`cut` 还要读一次名单 —— 两段之和。
 * 过了期限照没答复说（那一句在不在待发里看推来的成品）。
 */
const SAY_BUDGET_MS = 2 * PUT_WAIT_MS + QUEUE_BUDGET_MS;

export const CHANNEL_OUTBOX: OutboxIo = {
  say: (req) => callTyped(LOCAL, "outbox-say", req, budgetWithin(SAY_BUDGET_MS)),
  // 桌子问那台撤也是读名单那一份期限，这一问要比它长（加一份路上的余量），不先于桌子超时。
  withdraw: (req) => callTyped(LOCAL, "outbox-withdraw", req, budgetWithin(2 * QUEUE_BUDGET_MS)),
  listed: (req) => callTyped(LOCAL, "outbox-listed", req, budgetWithin(QUEUE_BUDGET_MS)),
  ack: (req) => callTyped(LOCAL, "outbox-ack", req, budgetWithin(QUEUE_BUDGET_MS)),
  view: (req) => callTyped(LOCAL, "outbox-view", req, budgetWithin(QUEUE_BUDGET_MS)),
  adopt: (req) => callTyped(LOCAL, "outbox-adopt", req, budgetWithin(QUEUE_BUDGET_MS)),
  watch: (on) => watchTopic(LOCAL, "outbox", on),
};

/**
 * 迁一次（升级迁移：5.2.0 起有，5.4.0 删这一路）：旧版界面落在本地存储里的那一格待发，原样（`outbox-adopt` 照它收）；没有 ⇒ `null`。
 */
export function legacyPending(): unknown {
  return safeGetJson<unknown>(LS_KEYS.queuePending);
}

/** 迁一次：本机后端收下了旧格 ⇒ 清掉它（写成空，下回读到 `null` 不再交）。 */
export function dropLegacyPending(): void {
  safeSetJson(LS_KEYS.queuePending, null);
}
