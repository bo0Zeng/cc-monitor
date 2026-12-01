// 手机屏幕一格的页：noVNC（桌面同一份 npm 包，构建时铺进 assets 的 novnc/）＋ 它收的那个「像 WebSocket 的对象」。
// 同桌面 rfb-channel.ts 的做法：字节不走 WebSocket，走 Kotlin 交来的那一个 MessagePort（Kotlin 那一头经核心的流搬到那台）。
//
// Kotlin → 页：字串是 JSON（{t, id, …}）：open（开一块，view ＝ 只看）· up（流开成了）· end（流结束，said 为空 ＝ 好好关了）·
//   view（只看 / 能动）· drop（收掉）· b（base64 那一形的字节）；ArrayBuffer 是带编号的一段（头 4 字节编号，大端）。
// 页 → Kotlin：connected · ended（noVNC 连上 · 断开）· close（noVNC 关那一条）；字节同上两形（Kotlin 先说 hello 告诉用哪一形）。
/* global document, window, btoa, atob, queueMicrotask */
import RFB from "/novnc/core/rfb.js";

const HEAD = 4;
let port = null;
let buffers = true;
const blocks = new Map();

function tell(m) {
  if (port !== null) port.postMessage(JSON.stringify(m));
}

function b64(bytes) {
  let s = "";
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
  return btoa(s);
}

function unb64(s) {
  const bin = atob(s);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out.buffer;
}

/** noVNC 收的那个「像 WebSocket 的对象」：两向原样；流开成之前 · onmessage 挂上之前到的先攒，隔一拍按序交；结束恰一次；不重连。 */
class RfbPipe {
  constructor(id) {
    this.id = id;
    this.binaryType = "arraybuffer";
    this.protocol = "";
    this.readyState = "connecting";
    this.onopen = null;
    this.onerror = null;
    this.onclose = null;
    this.handler = null;
    this.early = [];
  }

  get onmessage() {
    return this.handler;
  }

  set onmessage(h) {
    this.handler = h;
    this.flushLater();
  }

  flushLater() {
    if (this.early.length === 0) return;
    queueMicrotask(() => {
      const now = this.handler;
      if (now === null || this.readyState !== "open") return;
      for (const data of this.early.splice(0)) now({ data });
    });
  }

  opened() {
    if (this.readyState !== "connecting") return;
    this.readyState = "open";
    if (this.onopen) this.onopen({});
    this.flushLater();
  }

  bytes(data) {
    if (this.readyState === "closed") return;
    if (this.handler === null || this.readyState !== "open" || this.early.length > 0) this.early.push(data);
    else this.handler({ data });
  }

  send(data) {
    if (this.readyState !== "open" || port === null) return;
    const view = data instanceof ArrayBuffer ? new Uint8Array(data) : new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
    if (buffers) {
      const out = new Uint8Array(HEAD + view.length);
      new DataView(out.buffer).setUint32(0, this.id);
      out.set(view, HEAD);
      port.postMessage(out.buffer);
    } else {
      tell({ t: "b", id: this.id, b: b64(view) });
    }
  }

  close() {
    if (this.readyState === "closed" || this.readyState === "closing") return;
    tell({ t: "close", id: this.id });
    this.end(true, "");
  }

  end(clean, said) {
    if (this.readyState === "closed") return;
    this.readyState = "closed";
    if (!clean && this.onerror) this.onerror({});
    if (this.onclose) this.onclose({ code: clean ? 1000 : 1006, reason: said, wasClean: clean });
  }
}

function open(id, viewOnly) {
  const el = document.createElement("div");
  el.className = "pic waiting";
  document.body.appendChild(el);
  const pipe = new RfbPipe(id);
  const block = { pipe, el, rfb: null };
  blocks.set(id, block);
  try {
    const rfb = new RFB(el, pipe, { shared: true });
    rfb.scaleViewport = true;
    rfb.resizeSession = false;
    rfb.background = "transparent";
    rfb.viewOnly = viewOnly;
    rfb.addEventListener("connect", () => {
      el.classList.remove("waiting");
      tell({ t: "connected", id });
    });
    rfb.addEventListener("disconnect", () => tell({ t: "ended", id }));
    block.rfb = rfb;
  } catch {
    pipe.close();
    tell({ t: "ended", id });
  }
}

function fromKotlin(e) {
  if (e.data instanceof ArrayBuffer) {
    if (e.data.byteLength < HEAD) return;
    const id = new DataView(e.data).getUint32(0);
    blocks.get(id)?.pipe.bytes(e.data.slice(HEAD));
    return;
  }
  const m = JSON.parse(e.data);
  const b = blocks.get(m.id);
  switch (m.t) {
    case "hello":
      buffers = m.buffers === true;
      break;
    case "open":
      open(m.id, m.view === true);
      break;
    case "up":
      b?.pipe.opened();
      break;
    case "b":
      b?.pipe.bytes(unb64(m.b));
      break;
    case "end":
      b?.pipe.end(m.said === undefined || m.said === null, m.said ?? "");
      break;
    case "view":
      if (b?.rfb) b.rfb.viewOnly = m.on === true;
      break;
    case "drop":
      if (b) {
        blocks.delete(m.id);
        b.rfb?.disconnect();
        b.el.remove();
      }
      break;
  }
}

// Kotlin 载好页之后交来一个口（主框架那一条消息，带着 ports[0]）。
window.addEventListener("message", (e) => {
  if (e.data !== "ccm-port" || e.ports.length === 0 || port !== null) return;
  port = e.ports[0];
  port.onmessage = fromKotlin;
});
