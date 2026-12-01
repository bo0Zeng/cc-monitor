// `@novnc/novnc`（MPL-2.0，原样不改）包里不带类型：这里只写屏幕那一格用到的那几样（`core/rfb.js` 的默认导出）。
declare module "@novnc/novnc" {
  /** noVNC 认的「像 WebSocket 的对象」：它点名要的那几格。 */
  export interface RawChannel {
    binaryType: string;
    readonly protocol: string;
    readonly readyState: string;
    onopen: ((e: never) => void) | null;
    onmessage: ((e: never) => void) | null;
    onerror: ((e: never) => void) | null;
    onclose: ((e: never) => void) | null;
    send(data: ArrayBuffer | ArrayBufferView): void;
    close(): void;
  }

  export default class RFB extends EventTarget {
    constructor(target: HTMLElement, urlOrChannel: string | RawChannel, options?: { shared?: boolean });
    viewOnly: boolean;
    scaleViewport: boolean;
    resizeSession: boolean;
    focusOnClick: boolean;
    background: string;
    disconnect(): void;
    focus(): void;
  }
}
