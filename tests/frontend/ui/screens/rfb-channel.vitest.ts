/**
 * noVNC 收的「像 WebSocket 的对象」背后接 chan 的流（`RfbChannel`）。开流那一下换成假的：记下 op · 入参，
 * 手里攥着 `onPiece` 往里灌字节与结束，`send` 记下交给流的每一段。
 */
import { describe, expect, it } from "vitest";
import { ChanError, type Piece, type Stream } from "../../../../src/comms/inward/chan";
import { RfbChannel, type OpenStream } from "../../../../src/frontend/ui/features/screens/rfb-channel";

interface Fake {
  open: OpenStream;
  opens: number;
  op: string;
  payload: unknown;
  sent: Uint8Array[];
  closed: number;
  push(p: Piece): void;
  /** 让开流那一下成 / 败。 */
  settle(err?: unknown): Promise<void>;
}

function fakeStream(): Fake {
  let onPiece: (p: Piece) => void = () => {};
  let resolve: (s: Stream) => void = () => {};
  let reject: (e: unknown) => void = () => {};
  const f: Fake = {
    opens: 0,
    op: "",
    payload: null,
    sent: [],
    closed: 0,
    push: (p) => onPiece(p),
    open: (_origin, op, payload, on) => {
      f.opens += 1;
      f.op = op;
      f.payload = JSON.parse(new TextDecoder().decode(payload));
      onPiece = on;
      return new Promise<Stream>((res, rej) => {
        resolve = res;
        reject = rej;
      });
    },
    async settle(err?: unknown) {
      if (err === undefined)
        resolve({
          send: (b) => {
            f.sent.push(b);
            return Promise.resolve();
          },
          close: () => void (f.closed += 1),
        });
      else reject(err);
      await Promise.resolve();
      await Promise.resolve();
    },
  };
  return f;
}

function events(ch: RfbChannel): string[] {
  const seen: string[] = [];
  ch.onopen = () => seen.push("open");
  ch.onerror = () => seen.push("error");
  ch.onclose = () => seen.push("close");
  ch.onmessage = (e) => seen.push(`msg:${Array.from(new Uint8Array(e.data as ArrayBuffer)).join(",")}`);
  return seen;
}

describe("RfbChannel：noVNC 那一侧的字节原样过 chan 的流", () => {
  it("开的是 screen-view、入参带屏名与 hold；开成 ⇒ onopen 一次、readyState open", async () => {
    const f = fakeStream();
    const ch = new RfbChannel("devbox", "qa", true, f.open);
    const seen = events(ch);
    expect(ch.readyState).toBe("connecting");
    expect(f.op).toBe("screen-view");
    expect(f.payload).toEqual({ screen: "qa", hold: true });
    await f.settle();
    expect(ch.readyState).toBe("open");
    expect(seen).toEqual(["open"]);
  });

  it("send 的字节原样到流里：交出去之后原缓冲被改写，流里那一份不变", async () => {
    const f = fakeStream();
    const ch = new RfbChannel("<local>", "qa", false, f.open);
    await f.settle();
    const buf = new Uint8Array([1, 2, 3, 4, 5]);
    ch.send(new Uint8Array(buf.buffer, 1, 3));
    buf.fill(9);
    expect(f.sent.map((b) => Array.from(b))).toEqual([[2, 3, 4]]);
  });

  it("流里来的字节原样交 onmessage，data 是 ArrayBuffer", async () => {
    const f = fakeStream();
    const ch = new RfbChannel("<local>", "qa", false, f.open);
    const seen = events(ch);
    let data: unknown = null;
    const msg = ch.onmessage;
    ch.onmessage = (e) => {
      data = e.data;
      msg?.(e);
    };
    await f.settle();
    const whole = new Uint8Array([7, 8, 9, 10]);
    f.push({ t: "bytes", bytes: whole.subarray(1, 3) });
    expect(data).toBeInstanceOf(ArrayBuffer);
    expect(seen).toEqual(["open", "msg:8,9"]);
  });

  it("字节先于 onmessage 挂上就到了（noVNC 晚一步接上）⇒ 挂上那一下按序交出、不丢", async () => {
    const f = fakeStream();
    const ch = new RfbChannel("<local>", "qa", false, f.open);
    await f.settle();
    f.push({ t: "bytes", bytes: new Uint8Array([1, 2]) });
    f.push({ t: "bytes", bytes: new Uint8Array([3]) });
    const got: number[][] = [];
    ch.onmessage = (e) => got.push(Array.from(new Uint8Array(e.data as ArrayBuffer)));
    // 挂上的同一个微任务里不交（noVNC 那时还没进等首句的状态）。
    expect(got).toEqual([]);
    f.push({ t: "bytes", bytes: new Uint8Array([4]) });
    await Promise.resolve();
    f.push({ t: "bytes", bytes: new Uint8Array([5]) });
    expect(got).toEqual([[1, 2], [3], [4], [5]]);
  });

  it("流还没开成字节就到了（noVNC 已挂上 onmessage）⇒ 先攒着，onopen 之后才按序交", async () => {
    const f = fakeStream();
    const ch = new RfbChannel("<local>", "qa", false, f.open);
    const seen = events(ch);
    f.push({ t: "bytes", bytes: new Uint8Array([1]) });
    expect(seen).toEqual([]);
    await f.settle();
    await Promise.resolve();
    expect(seen).toEqual(["open", "msg:1"]);
  });

  it("好好结束 ⇒ onclose 一次、没有 onerror", async () => {
    const f = fakeStream();
    const ch = new RfbChannel("<local>", "qa", false, f.open);
    const seen = events(ch);
    await f.settle();
    f.push({ t: "end", error: null, said: "", detail: "" });
    f.push({ t: "end", error: null, said: "", detail: "" });
    expect(seen).toEqual(["open", "close"]);
    expect(ch.readyState).toBe("closed");
    expect(ch.said).toBeNull();
  });

  it("结束带失败 ⇒ 先 onerror 再 onclose，said · detail 原样", async () => {
    const f = fakeStream();
    const ch = new RfbChannel("<local>", "qa", false, f.open);
    const seen = events(ch);
    await f.settle();
    f.push({ t: "end", error: { layer: "ours", why: "Broken" }, said: "假流给的那一句", detail: "假流的原话" });
    expect(seen).toEqual(["open", "error", "close"]);
    expect(ch.said).toBe("假流给的那一句");
    expect(ch.detail).toBe("假流的原话");
  });

  it("本端 close ⇒ 流关、onclose 一次，之后来的字节不再交", async () => {
    const f = fakeStream();
    const ch = new RfbChannel("<local>", "qa", false, f.open);
    const seen = events(ch);
    await f.settle();
    ch.close();
    ch.close();
    f.push({ t: "bytes", bytes: new Uint8Array([1]) });
    expect(f.closed).toBe(1);
    expect(seen).toEqual(["open", "close"]);
  });

  it("没开成 ⇒ onerror ＋ onclose，said · detail 是抛出的那一句与原话；之后不再开流", async () => {
    const f = fakeStream();
    const ch = new RfbChannel("<local>", "qa", true, f.open);
    const seen = events(ch);
    await f.settle(new ChanError({ layer: "peer", why: "refused", body: new Uint8Array() }, "别处正接手这块屏", "held_elsewhere"));
    expect(seen).toEqual(["error", "close"]);
    expect(ch.said).toBe("别处正接手这块屏");
    expect(ch.detail).toBe("held_elsewhere");
    expect(f.opens).toBe(1);
  });
});
