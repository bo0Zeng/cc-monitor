/**
 * 通道 · **webview 手里那一半** —— `call(origin, op, payload, budget)` 在主界面上的样子。
 *
 * 它与 `chan/client.rs`（进程外前端那一半）是同一件东西的两个住址，同住通信层 crate `comms-inward` 的目录、同归边界判据管：
 * 只认**地址**（`origin`）· **操作名**（不透明串）· **载荷**（不透明字节）；`op` 是什么、载荷长什么样，只有调用方与后端知道。
 *
 * # 形状
 *
 * ```text
 * 调用方 ──chan.call(origin, op, payload, budget)──▶ 本文件 ──Tauri IPC（包装层 chan_call）──▶ monitor
 *                                                    第 0 跳                                   第 1 跳在那边
 * ```
 *
 * - **期限**：`Budget.until` 是**绝对时刻**（`performance.now()` 钟面，单调）。过线换成「还剩多少」；
 *   已经过了 ⇒ 交 `0`，monitor 回 `Hop{0 write, NotSent, Overrun}`，**后端那一跳一个字节都不发**（`§10.4` 那张表第一行）。
 *   第 1 跳的上界由 monitor 那一侧执行（`chan/webview.rs` → `router::settle`）⇒ **本文件零定时器**。
 * - **错误三层**（`§3.3.1`）：`hop`（传输错，带跳号 ＋ `reach`）· `peer`（对端说不认 / 说不行，后者带不透明体）·
 *   `ours`（我们自己错）。monitor 交回来的是回环那条同一份线上形状（`wire::err_to_wire`），这里解回三层；
 *   解不出来的一律 `ours/Broken`（对端说的话解不出来 = 内部不变量破了），**不猜**。
 *
 * # `subscribe(origin, kind, from, want)`
 *
 * ```text
 * 调用方 ──chan.subscribe(origin, kind, from, want, sink)──▶ 本文件 ──包装层 chan_subscribe──▶ monitor（句柄）
 *        ◀── sink(items) ── 本文件 ◀── 窗口作用域的 Tauri 事件 `chan-items` {sub, items} ──
 *        ── sub.want(n) / sub.stop() ──▶ chan_want / chan_stop
 * ```
 *
 * - **不返回 `Result`**（`§3.3.5`）：订一台现在看不见的机器是合法的 —— 第一格 `unseen`；说不了的原位 `closed`。
 *   登记那一跳本身失败（包装层抛）⇒ 原位 `closed{ours: Broken}`，返回的 `Sub` 是一个撤了的。
 * - **编号本文件给**（每页从 1 起）：格可能先于登记那一跳的应答到达 —— 编号与 `sink` 先记在这里才不丢。
 * - **体是文本**：webview 这一跳是 Tauri 事件（JSON），二进制过不来 ⇒ 句柄的字节按 UTF-8 原样装成字符串。
 *   本文件**不解析**它（`closed{peer}` 的体同）；读它的是调用方（`events.ts`）。
 * - **credit**：`want` 由调用方给（它知道自己还能吃多少）；本文件只转交，不排队、不丢 ——
 *   丢是句柄那一侧的事，丢了它原位给 `gap`（`§3.3.4`「丢必须说」）。
 * - 解不出的一格 ⇒ 交一格 `closed{ours: Broken}` 并撤掉这条订阅（对端说的话解不出来 = 不变量破了），**不猜**。
 *
 * # `stream(origin, op, payload, budget, onPiece)`
 *
 * 一条流一条 `Channel`（`chan/webview.rs::chan_stream` 的 `on`）：往这边来的字节原样（`ArrayBuffer`，不过 JSON）· 额度 `{credit}` ·
 * 结束 `{end: null | 失败}` 都在这一条里按序到（消息格式只住 `chan/webview.rs`）；往那边说的三样各一条命令。
 * 收到的字节交给调用方之后当场还同样多的额度；写按那边给的额度发、用完就等。订阅照旧走事件（Channel 的大消息会被之后的事件超车）。
 *
 * # 买不到
 *
 * - **不买撤单**（一问发出去就等到结局或期限）· **不买重连**（这一跳是进程内 IPC，没有「连接」可断）。
 * - **`subscribe` 没有续传**：webview 页面一重载 JS 状态全没，游标无处可存 ⇒ 句柄对 `from` 原位说用法错。
 */
import { Channel } from "@tauri-apps/api/core";
import { getCurrentWebviewWindow } from "@tauri-apps/api/webviewWindow";
import { commands } from "../../frontend/ui/ipc/commands";
import type { Machine } from "../../frontend/ui/ipc/origin";
import { CHAN_ITEMS } from "../../frontend/ui/generated/shell-names";

/**
 * 一次调用的期限。`until` 是绝对时刻（`performance.now()` 钟面），**调用者给，本文件不造**
 * （造它的那一手在调用方那一侧：`ipc/chan-caller.ts::budgetWithin`，`X5`：通信层里零「重新 `now() + …`」）。
 */
export interface Budget {
  readonly until: number;
}

/** 离期限还剩多少毫秒（已过则为零）。**只在过线那一下用** —— 与 `wire.rs::Budget::remaining` 同一件事。 */
export function remaining(budget: Budget): number {
  return Math.max(0, Math.floor(budget.until - performance.now()));
}

export type HopTag = "open" | "auth" | "write" | "read" | "wait";
export type Reach = "NotSent" | "Sent" | "Unknown";
export type HopFault = "Unreachable" | "Dropped" | "Overrun" | "Full";
export type OursFault = "Cancelled" | "Misuse" | "Broken";

/** `§3.3.1` 的三层。 */
export type CallError =
  | { layer: "hop"; at: { idx: number; tag: HopTag }; reach: Reach; why: HopFault }
  | { layer: "peer"; why: "unsupported" }
  | { layer: "peer"; why: "refused"; body: Uint8Array }
  | { layer: "ours"; why: OursFault };

/**
 * `call` 失败时抛的那一个。`error` 是分好层的结局（调用方要按层 / 按码分支的读它）；`message` 是给人看的那一句、
 * `detail` 是「复制详情」那几行，都由 monitor 写好交回（[`saidOfFail`] · [`detailOfFail`]），本侧不按层另写。
 */
export class ChanError extends Error {
  constructor(
    readonly error: CallError,
    said = "",
    readonly detail = "",
  ) {
    super(said);
    this.name = "ChanError";
  }
}

const HOP_TAGS: readonly string[] = ["open", "auth", "write", "read", "wait"];
const REACHES: readonly string[] = ["NotSent", "Sent", "Unknown"];
const HOP_FAULTS: readonly string[] = ["Unreachable", "Dropped", "Overrun", "Full"];
const OURS_FAULTS: readonly string[] = ["Cancelled", "Misuse", "Broken"];

const BROKEN: CallError = { layer: "ours", why: "Broken" };

/** monitor 交回来的失败里那份复制详情（`{ …, detail }`）；没有 / 形状不对 ⇒ 空串。 */
export function detailOfFail(raw: unknown): string {
  return stringField(raw, "detail");
}

/** monitor 交回来的失败里给人看的那一句（`{ …, said }`，`chan/said.rs` 写）；没有 / 形状不对 ⇒ 空串（调用方按自己那件事说）。 */
export function saidOfFail(raw: unknown): string {
  return stringField(raw, "said");
}

function stringField(raw: unknown, key: "said" | "detail"): string {
  if (raw === null || typeof raw !== "object") return "";
  const v = (raw as Record<string, unknown>)[key];
  return typeof v === "string" ? v : "";
}

/**
 * monitor 交回来的失败（`{ err, body }`，`err` 是 `wire::WireErr` 的线上形状）⇒ 三层。
 * 认不出的形状一律 `ours/Broken`（`wire.rs` 头注：「解不出来的头一律 Broken，不猜、不补默认值」）。
 */
export function decodeFail(raw: unknown): CallError {
  if (raw === null || typeof raw !== "object") return BROKEN;
  const { err, body } = raw as { err?: unknown; body?: unknown };
  const bytes = Array.isArray(body) && body.every((b) => Number.isInteger(b) && b >= 0 && b <= 255)
    ? Uint8Array.from(body as number[])
    : null;
  if (bytes === null) return BROKEN;
  if (err === "Unsupported") return { layer: "peer", why: "unsupported" };
  if (err === "Refused") return { layer: "peer", why: "refused", body: bytes };
  if (err !== null && typeof err === "object") {
    const o = err as Record<string, unknown>;
    const hop = o.Hop as Record<string, unknown> | undefined;
    if (hop !== undefined && hop !== null && typeof hop === "object") {
      const { idx, tag, reach, why } = hop;
      if (
        typeof idx === "number" &&
        Number.isInteger(idx) &&
        typeof tag === "string" &&
        HOP_TAGS.includes(tag) &&
        typeof reach === "string" &&
        REACHES.includes(reach) &&
        typeof why === "string" &&
        HOP_FAULTS.includes(why)
      ) {
        return {
          layer: "hop",
          at: { idx, tag: tag as HopTag },
          reach: reach as Reach,
          why: why as HopFault,
        };
      }
      return BROKEN;
    }
    if (typeof o.Ours === "string" && OURS_FAULTS.includes(o.Ours)) {
      return { layer: "ours", why: o.Ours as OursFault };
    }
  }
  return BROKEN;
}

/**
 * 那台机器的能力事实（monitor 那边的 `chan::wire::Offer` 判完之后的一份拷贝，`chan/webview.rs::OfferView`）。
 * 本侧**只查成员**，不另算：做不到的那几条带码与置灰时说的那一句（monitor 写好）。
 */
export interface Offer {
  readonly ops: readonly string[];
  readonly unavailable: readonly (readonly [string, string, string])[];
}

/** 每台一份：第一次对它 `call` 时去问（不等它），通道那一跳出了事就作废（重连之后可能换了一份）。 */
const offers = new Map<Machine, Offer | null>();
const asking = new Map<Machine, Promise<Offer | null>>();

const strings = (v: unknown): v is string[] => Array.isArray(v) && v.every((x) => typeof x === "string");

/** monitor 交回来的那一份 ⇒ `Offer`；形状不对 ⇒ `null`（当作没把握，不猜）。 */
export function decodeOffer(raw: unknown): Offer | null {
  if (raw === null || typeof raw !== "object") return null;
  const { ops, unavailable } = raw as Record<string, unknown>;
  const rows =
    Array.isArray(unavailable) &&
    unavailable.every((p) => Array.isArray(p) && p.length === 3 && strings(p));
  if (!strings(ops) || !rows) return null;
  return { ops, unavailable: unavailable as [string, string, string][] };
}

function askOffer(origin: Machine): Promise<Offer | null> {
  const inFlight = asking.get(origin);
  if (inFlight) return inFlight;
  const p = commands
    .chan_offer({ origin })
    .then(
      (raw) => {
        const o = decodeOffer(raw);
        offers.set(origin, o);
        return o;
      },
      () => null,
    )
    .finally(() => asking.delete(origin));
  asking.set(origin, p);
  return p;
}

/** `§3.3.4` 流里的一格（webview 这一跳的样子：体是文本，见头注）。 */
export type Item =
  | { t: "frame"; seq: number; body: string }
  /** `toSeq === null`：知道这里丢了、不知道丢到哪（超长整行没读进来）；补法与有界那一形相同。 */
  | { t: "gap"; fromSeq: number; toSeq: number | null }
  | { t: "unseen"; at: { idx: number; tag: HopTag }; why: HopFault }
  | { t: "seen"; from: Uint8Array | null }
  | { t: "closed"; by: { peer: string } | { ours: OursFault } };

/** 一条订阅往回说的两个动作（`§3.3.0` 的 `Sub`）。 */
export interface Sub {
  /** 背压信号：订阅方报「我还能吃多少」（credit，累加）。 */
  want(more: number): void;
  /** 撤订阅（本地撤单）：之后一格都不再交给 sink。 */
  stop(): void;
}

const BROKEN_ITEM: Item = { t: "closed", by: { ours: "Broken" } };

const isNat = (v: unknown): v is number => typeof v === "number" && Number.isInteger(v) && v >= 0;

/**
 * monitor 交来的一格（`chan/webview.rs::WebviewItem` 的线上形状，跨语言金样
 * `tests/__fixtures__/chan-webview-items.golden.json`）⇒ `Item`。认不出 ⇒ `null`（调用方按「坏了」处置）。
 */
export function decodeItem(raw: unknown): Item | null {
  if (raw === null || typeof raw !== "object") return null;
  const o = raw as Record<string, unknown>;
  switch (o.t) {
    case "frame":
      return isNat(o.seq) && typeof o.body === "string" ? { t: "frame", seq: o.seq, body: o.body } : null;
    case "gap":
      if (isNat(o.from_seq) && o.to_seq === undefined) return { t: "gap", fromSeq: o.from_seq, toSeq: null };
      return isNat(o.from_seq) && isNat(o.to_seq) && o.from_seq <= o.to_seq
        ? { t: "gap", fromSeq: o.from_seq, toSeq: o.to_seq }
        : null;
    case "unseen":
      return isNat(o.idx) &&
        typeof o.tag === "string" &&
        HOP_TAGS.includes(o.tag) &&
        typeof o.why === "string" &&
        HOP_FAULTS.includes(o.why)
        ? { t: "unseen", at: { idx: o.idx, tag: o.tag as HopTag }, why: o.why as HopFault }
        : null;
    case "seen": {
      if (o.from === null) return { t: "seen", from: null };
      const f = o.from;
      return Array.isArray(f) && f.every((b) => Number.isInteger(b) && b >= 0 && b <= 255)
        ? { t: "seen", from: Uint8Array.from(f as number[]) }
        : null;
    }
    case "closed_by_peer":
      return typeof o.body === "string" ? { t: "closed", by: { peer: o.body } } : null;
    case "closed_by_ours":
      return typeof o.why === "string" && OURS_FAULTS.includes(o.why)
        ? { t: "closed", by: { ours: o.why as OursFault } }
        : null;
    default:
      return null;
  }
}

/** 本页的订阅：编号 ⇒ 交格的那个 sink（编号每页从 1 起，见头注）。 */
const sinks = new Map<number, (items: Item[]) => void>();
let nextSubId = 1;
let listening: Promise<unknown> | null = null;

/** 一次投递（`{sub, items}`）⇒ 解码后交给那条订阅的 sink。解不出的 ⇒ 交 `Broken` 并撤掉。 */
function dispatchDelivery(raw: unknown): void {
  if (raw === null || typeof raw !== "object") return;
  const { sub, items } = raw as { sub?: unknown; items?: unknown };
  if (!isNat(sub)) return;
  const sink = sinks.get(sub);
  if (!sink) return; // 撤了之后才到的格：本地撤单立即，之后一格都不交
  const out: Item[] = [];
  let broken = !Array.isArray(items);
  for (const it of Array.isArray(items) ? (items as unknown[]) : []) {
    const d = decodeItem(it);
    if (d === null) {
      broken = true;
      break;
    }
    out.push(d);
  }
  if (broken) {
    sinks.delete(sub);
    void commands.chan_stop({ id: sub }).catch(() => {});
    out.push(BROKEN_ITEM);
  }
  if (out.length > 0) sink(out);
}

/** 流里收到的一格：原样字节，或恰好一次的结束（`error === null` ＝ 好好关了；否则三层，带 monitor 写好的那一句与复制详情）。 */
export type Piece =
  | { t: "bytes"; bytes: Uint8Array }
  | { t: "end"; error: CallError | null; said: string; detail: string };

/** 一条开着的流往那边说的两个动作。 */
export interface Stream {
  /** 写一段原样字节：按那边给的额度发，额度用完就等；流关了 ⇒ 抛 [`ChanError`]（`ours/Cancelled`）。 */
  send(bytes: Uint8Array): Promise<void>;
  /** 本端关（好好关）。之后 `onPiece` 不再收到什么。 */
  close(): void;
}

/** 一条流一开始给那边的额度（字节）：收到的字节交给调用方之后当场还，所以它只是「路上最多压着多少」。 */
const STREAM_CREDIT = 256 * 1024;
let nextStreamId = 1;

const ENDED_HERE: CallError = { layer: "ours", why: "Cancelled" };

/** Channel 上来的一条 ⇒ 原样字节（`ArrayBuffer` / `Uint8Array` / 字节数组）；不是字节 ⇒ `null`。 */
function bytesOf(raw: unknown): Uint8Array | null {
  if (raw instanceof ArrayBuffer) return new Uint8Array(raw);
  if (raw instanceof Uint8Array) return raw;
  if (Array.isArray(raw) && raw.every((b) => Number.isInteger(b) && b >= 0 && b <= 255)) return Uint8Array.from(raw as number[]);
  return null;
}

/** 前端对通信层的说法（`§3.1`：前端只有两个动作）。 */
export const chan = {
  /** 那台的能力事实：先问一次（`null` = 没有控制通道）。 */
  offer(origin: Machine): Promise<Offer | null> {
    return askOffer(origin);
  },

  /** 手里那份（没问过 ⇒ `undefined`；界面画菜单时用它，同时 `offer()` 去补）。 */
  cachedOffer(origin: Machine): Offer | null | undefined {
    return offers.get(origin);
  },

  /**
   * 一次性请求。失败一定抛一个 [`ChanError`]，**永远不会**「返回一个空答案」。
   * 载荷两个方向都原样：本文件不 `JSON.parse`、不 `JSON.stringify`。
   * `view`：出口的声明（要哪几格 · 哪几格不要），原样搬进后端的请求信封、不进载荷；本文件不读它。没给 ⇒ 全量。
   */
  async call(origin: Machine, op: string, payload: Uint8Array, budget: Budget, view: object | null = null): Promise<Uint8Array> {
    // 期限早已过也照样交给 monitor（`leftMs: 0`）：它一个字节都不往后端发、回「已超时 · 未执行」那一句。
    return commands.chan_call({ origin, op, payload: Array.from(payload), view, leftMs: remaining(budget) }).then(
      (buf) => new Uint8Array(buf),
      (raw: unknown) => {
        const e = decodeFail(raw);
        if (e.layer === "hop") offers.delete(origin);
        throw new ChanError(e, saidOfFail(raw), detailOfFail(raw));
      },
    );
  },

  /**
   * 订阅（`§3.3.0`）。**不失败**：说不了的在流里原位说（`§3.3.5`）。返回时 monitor 那一侧已经登记好了
   * （调用方可以放心地接着做「会触发交格」的事，比如发 `frontend-ready`）。
   * `from`：续传游标（不透明；webview 这一跳的句柄不支持，给了就原位 `closed`）。`want`：一开始能吃多少格。
   */
  async subscribe(
    origin: Machine,
    kind: string,
    from: Uint8Array | null,
    want: number,
    sink: (items: Item[]) => void,
  ): Promise<Sub> {
    listening ??= getCurrentWebviewWindow().listen<unknown>(CHAN_ITEMS, (e) => {
      dispatchDelivery(e.payload);
    });
    const id = nextSubId++;
    sinks.set(id, sink);
    const sub: Sub = {
      want: (more) => {
        if (!sinks.has(id) || more <= 0) return;
        // 〔E §3.3〕信用报不上去 ⇒ monitor 那一侧再也不会交格（实时格没信用就丢）——原先这里吞掉，
        //   流**静默停住**。按本对象的契约「说不了的在流里原位说」：撤单、交一格 `closed{ours: Broken}`
        //   （与登记那一跳失败同一形），由消费方出声。
        void commands.chan_want({ id, more }).catch(() => {
          if (!sinks.delete(id)) return;
          void commands.chan_stop({ id }).catch(() => {});
          sink([BROKEN_ITEM]);
        });
      },
      stop: () => {
        if (!sinks.delete(id)) return;
        void commands.chan_stop({ id }).catch(() => {});
      },
    };
    try {
      await listening;
      await commands.chan_subscribe({
        origin,
        kind,
        from: from === null ? null : Array.from(from),
        want,
        id,
      });
    } catch {
      if (sinks.delete(id)) sink([BROKEN_ITEM]);
    }
    return sub;
  },

  /**
   * 开一条「流」（`chan/webview.rs::chan_stream`，一条流一条 Channel）：往这边来的字节 · 额度 · 结束都在那条 Channel 里按序到 ——
   * 字节原样交 `onPiece`、当场还同样多的额度；结束恰好一次。开不成 ⇒ 抛 [`ChanError`]（同 `call`）。
   * `payload` 原样（本文件不解释它）；期限只管开那一下。
   */
  async stream(
    origin: Machine,
    op: string,
    payload: Uint8Array,
    budget: Budget,
    onPiece: (p: Piece) => void,
  ): Promise<Stream> {
    const id = nextStreamId++;
    let credit = 0;
    let ended = false;
    // 等额度的（几次 `send` 同时等也都叫得醒）；额度到了 · 结束都一起叫醒。
    const waiters: Array<() => void> = [];
    const wakeAll = (): void => {
      for (const w of waiters.splice(0)) w();
    };
    // 几次 `send` 排成一条：上一段写完才写下一段，字节不交错。
    let tail: Promise<void> = Promise.resolve();
    const finish = (p: Piece): void => {
      if (ended) return;
      ended = true;
      wakeAll();
      onPiece(p);
    };
    const broken = (): void => {
      if (ended) return;
      void commands.chan_stream_shut({ id, ok: false }).catch(() => {});
      finish({ t: "end", error: BROKEN, said: "", detail: "" });
    };
    const on = new Channel<ArrayBuffer>();
    on.onmessage = (raw: unknown) => {
      if (ended) return;
      const bytes = bytesOf(raw);
      if (bytes !== null) {
        onPiece({ t: "bytes", bytes });
        if (bytes.length > 0) void commands.chan_stream_credit({ id, more: bytes.length }).catch(() => broken());
        return;
      }
      if (raw === null || typeof raw !== "object") return broken();
      const o = raw as Record<string, unknown>;
      if (isNat(o.credit)) {
        credit += o.credit;
        wakeAll();
        return;
      }
      if ("end" in o) {
        if (o.end === null) return finish({ t: "end", error: null, said: "", detail: "" });
        return finish({ t: "end", error: decodeFail(o.end), said: saidOfFail(o.end), detail: detailOfFail(o.end) });
      }
      broken();
    };
    await commands
      .chan_stream({ origin, op, payload: Array.from(payload), leftMs: remaining(budget), credit: STREAM_CREDIT, id, on })
      .catch((raw: unknown) => {
        ended = true;
        const e = decodeFail(raw);
        if (e.layer === "hop") offers.delete(origin);
        throw new ChanError(e, saidOfFail(raw), detailOfFail(raw));
      });
    return {
      send(bytes: Uint8Array): Promise<void> {
        const run = async (): Promise<void> => {
          let at = 0;
          while (at < bytes.length) {
            while (credit === 0 && !ended) await new Promise<void>((r) => waiters.push(r));
            if (ended) throw new ChanError(ENDED_HERE);
            const n = Math.min(credit, bytes.length - at);
            credit -= n;
            await commands.chan_stream_bytes({ id, body: Array.from(bytes.subarray(at, at + n)) });
            at += n;
          }
        };
        const mine = tail.then(run);
        tail = mine.catch(() => {});
        return mine;
      },
      close(): void {
        if (ended) return;
        ended = true;
        wakeAll();
        void commands.chan_stream_shut({ id, ok: true }).catch(() => {});
      },
    };
  },
};
