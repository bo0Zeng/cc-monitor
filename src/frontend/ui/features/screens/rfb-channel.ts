/**
 * noVNC 的 `RFB` 收的那个「像 WebSocket 的对象」（它点名要 `send` · `close` · `binaryType` · `onopen` · `onmessage` · `onerror` ·
 * `protocol` · `readyState`，再加 `onclose`），背后是一条 chan 的「流」：`chan.stream(那台, "screen-view", {screen, hold})`。
 * 开流在构造那一下起；字节两向原样；结束恰一次（`onclose`；结束带失败 ⇒ 先 `onerror`）。不重连：要再连就另建一个。
 * `readyState` 用 RTCDataChannel 那一套字（noVNC 两套都认）。
 */
import { chan, ChanError, type Piece, type Stream } from "../../../../comms/inward/chan";
import { budgetWithin } from "../../ipc/chan-caller";
import type { Machine } from "../../ipc/origin";

/** 看屏那一种流的名字（后端登记处 `screen-view`）。 */
const VIEW_OP = "screen-view";

/** 开流那一下的期限（远端那一形要在池里那条连接上另开一条通道）。 */
const OPEN_BUDGET_MS = 20_000;

type ReadyState = "connecting" | "open" | "closing" | "closed";

/** 交给 noVNC 的那一件事件（它只读 `data` · `code` · `reason` · `wasClean` 这几格）。 */
export interface ChannelEvent {
  readonly data?: ArrayBuffer;
  readonly code?: number;
  readonly reason?: string;
  readonly wasClean?: boolean;
}

/** 开流的那一下（缺省是真的 `chan.stream`；测试换成假的）。 */
export type OpenStream = (origin: Machine, op: string, payload: Uint8Array, onPiece: (p: Piece) => void) => Promise<Stream>;

const realOpen: OpenStream = (origin, op, payload, onPiece) => chan.stream(origin, op, payload, budgetWithin(OPEN_BUDGET_MS), onPiece);

/** 一段字节的一份独立的拷贝（交给 noVNC · 交给流之后对方都可能复用那块缓冲）。 */
function own(view: ArrayBufferView): ArrayBuffer {
  return new Uint8Array(view.buffer, view.byteOffset, view.byteLength).slice().buffer;
}

export class RfbChannel {
  binaryType = "arraybuffer";
  readonly protocol = "";
  readyState: ReadyState = "connecting";
  onopen: ((e: ChannelEvent) => void) | null = null;
  onerror: ((e: ChannelEvent) => void) | null = null;
  onclose: ((e: ChannelEvent) => void) | null = null;
  /** 没开成 · 结束带失败时那一句（后端写好的）；好好结束 ⇒ `null`。 */
  said: string | null = null;
  /** 那一句的原话（复制详情用）。 */
  detail = "";
  private stream: Stream | null = null;
  private handler: ((e: ChannelEvent) => void) | null = null;
  /**
   * 还交不出去时就到了的字节：流还没开成（Channel 的消息可能先于开流那一问的回答到）· `onmessage` 还没挂上（noVNC 晚一步接上）。
   * 服务先说的那一句不能丢。
   */
  private early: ArrayBuffer[] = [];

  get onmessage(): ((e: ChannelEvent) => void) | null {
    return this.handler;
  }

  /** 挂上之后把先到的按序交出去（[`flushLater`]）。 */
  set onmessage(h: ((e: ChannelEvent) => void) | null) {
    this.handler = h;
    this.flushLater();
  }

  /**
   * 开成了 · 挂上了，就隔一拍按序交出先到的那几段（noVNC 先挂 `onmessage`、同一拍里才进「等服务先说那一句」的状态，当场交它认不出）；
   * 交完之前新到的照样排在后面。
   */
  private flushLater(): void {
    if (this.early.length === 0) return;
    queueMicrotask(() => {
      const now = this.handler;
      if (now === null || this.readyState !== "open") return;
      for (const data of this.early.splice(0)) now({ data });
    });
  }

  constructor(origin: Machine, screen: string, hold: boolean, open: OpenStream = realOpen) {
    const payload = new TextEncoder().encode(JSON.stringify({ screen, hold }));
    open(origin, VIEW_OP, payload, (p) => this.piece(p)).then(
      (s) => {
        if (this.readyState !== "connecting") {
          // 开成之前本端已经关了（或那一头已经说完了）⇒ 这一条不要了。
          s.close();
          return;
        }
        this.stream = s;
        this.readyState = "open";
        this.onopen?.({});
        this.flushLater();
      },
      (e: unknown) => {
        if (this.readyState === "closed") return;
        this.said = e instanceof Error ? e.message : String(e);
        this.detail = e instanceof ChanError ? e.detail : "";
        this.end(false);
      },
    );
  }

  send(data: ArrayBuffer | ArrayBufferView): void {
    if (this.readyState !== "open" || this.stream === null) return;
    const bytes = new Uint8Array(data instanceof ArrayBuffer ? data.slice(0) : own(data));
    // 流断了那一下由 `end` 那一格收（onPiece 会说），这里不另报。
    this.stream.send(bytes).catch(() => {});
  }

  close(): void {
    if (this.readyState === "closed" || this.readyState === "closing") return;
    this.stream?.close();
    this.end(true);
  }

  private piece(p: Piece): void {
    if (this.readyState === "closed") return;
    if (p.t === "bytes") {
      const data = own(p.bytes);
      if (this.handler === null || this.readyState !== "open" || this.early.length > 0) this.early.push(data);
      else this.handler({ data });
      return;
    }
    if (p.error !== null) {
      this.said = p.said;
      this.detail = p.detail;
    }
    this.end(p.error === null);
  }

  private end(clean: boolean): void {
    if (this.readyState === "closed") return;
    this.readyState = "closed";
    if (!clean) this.onerror?.({});
    this.onclose?.({ code: clean ? 1000 : 1006, reason: this.said ?? "", wasClean: clean });
  }
}
