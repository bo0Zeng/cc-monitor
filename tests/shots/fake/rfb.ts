/**
 * 截图台里的假 RFB 服务（屏幕那一格的画面）：站在「流」那一头，说 RFB 3.8、只给 None、ServerInit 给一块画好的桌面，
 * 头一回整屏的画面请求回一帧 Raw（照客户端 SetPixelFormat 定的像素格式），之后的增量请求不回（画面不变）。
 * 不连真屏、不起 X；字节只在页里来回。
 */

/** 桌面上的一块（窗口 · 标题栏 · 任务栏）：左上角 · 宽高 · 颜色。 */
interface Block {
  x: number;
  y: number;
  w: number;
  h: number;
  rgb: [number, number, number];
}

/** 一张画好的桌面：深蓝底 ＋ 一个浏览器窗口 ＋ 一个对话框 ＋ 底下一条任务栏。 */
const DESKTOP: readonly Block[] = [
  { x: 0, y: 0, w: 4000, h: 4000, rgb: [33, 45, 62] },
  { x: 80, y: 60, w: 560, h: 380, rgb: [236, 236, 236] },
  { x: 80, y: 60, w: 560, h: 28, rgb: [196, 196, 196] },
  { x: 100, y: 110, w: 300, h: 18, rgb: [120, 160, 220] },
  { x: 100, y: 140, w: 500, h: 10, rgb: [200, 200, 200] },
  { x: 100, y: 160, w: 460, h: 10, rgb: [200, 200, 200] },
  { x: 100, y: 180, w: 480, h: 10, rgb: [200, 200, 200] },
  { x: 420, y: 220, w: 420, h: 260, rgb: [250, 250, 250] },
  { x: 420, y: 220, w: 420, h: 28, rgb: [180, 180, 186] },
  { x: 700, y: 430, w: 120, h: 32, rgb: [201, 100, 66] },
];

function colorAt(x: number, y: number, height: number): [number, number, number] {
  if (y >= height - 30) return [20, 24, 30];
  let c: [number, number, number] = [0, 0, 0];
  for (const b of DESKTOP) if (x >= b.x && x < b.x + b.w && y >= b.y && y < b.y + b.h) c = b.rgb;
  return c;
}

/** 客户端说的像素格式（只认真彩色那几格）。 */
interface PixelFormat {
  bpp: number;
  bigEndian: boolean;
  rShift: number;
  gShift: number;
  bShift: number;
}

const be16 = (n: number): number[] => [(n >> 8) & 255, n & 255];
const be32 = (n: number): number[] => [(n >>> 24) & 255, (n >> 16) & 255, (n >> 8) & 255, n & 255];

/** 一条流那一头的假服务：`hello` 是它先说的那一句；`feed` 收客户端的字节，交回要回的那几段。 */
export class FakeRfb {
  private buf = new Uint8Array(0);
  private stage: "version" | "security" | "init" | "messages" = "version";
  private pf: PixelFormat = { bpp: 32, bigEndian: false, rShift: 16, gShift: 8, bShift: 0 };
  private sent = false;

  constructor(
    readonly width: number,
    readonly height: number,
    readonly name: string,
  ) {}

  hello(): Uint8Array {
    return new TextEncoder().encode("RFB 003.008\n");
  }

  feed(bytes: Uint8Array): Uint8Array[] {
    const joined = new Uint8Array(this.buf.length + bytes.length);
    joined.set(this.buf);
    joined.set(bytes, this.buf.length);
    this.buf = joined;
    const out: Uint8Array[] = [];
    for (;;) {
      const n = this.step(out);
      if (n === 0) break;
      this.buf = this.buf.slice(n);
    }
    return out;
  }

  /** 吃掉开头完整的一段、回它占了几字节；不够一段 ⇒ 0。 */
  private step(out: Uint8Array[]): number {
    const b = this.buf;
    if (this.stage === "version") {
      if (b.length < 12) return 0;
      this.stage = "security";
      out.push(new Uint8Array([1, 1]));
      return 12;
    }
    if (this.stage === "security") {
      if (b.length < 1) return 0;
      this.stage = "init";
      out.push(new Uint8Array(be32(0)));
      return 1;
    }
    if (this.stage === "init") {
      if (b.length < 1) return 0;
      this.stage = "messages";
      const name = new TextEncoder().encode(this.name);
      const pf = [32, 24, 0, 1, ...be16(255), ...be16(255), ...be16(255), 16, 8, 0, 0, 0, 0];
      out.push(new Uint8Array([...be16(this.width), ...be16(this.height), ...pf, ...be32(name.length), ...name]));
      return 1;
    }
    if (b.length < 1) return 0;
    const len = this.messageLength(b);
    if (len === null || b.length < len) return 0;
    if (b[0] === 0) {
      this.pf = { bpp: b[4]!, bigEndian: b[6] !== 0, rShift: b[14]!, gShift: b[15]!, bShift: b[16]! };
    } else if (b[0] === 3 && (b[1] === 0 || !this.sent)) {
      this.sent = true;
      out.push(this.frame());
    }
    return len;
  }

  private messageLength(b: Uint8Array): number | null {
    const u16 = (i: number): number | null => (b.length >= i + 2 ? (b[i]! << 8) | b[i + 1]! : null);
    const u32 = (i: number): number | null => (b.length >= i + 4 ? ((b[i]! << 24) | (b[i + 1]! << 16) | (b[i + 2]! << 8) | b[i + 3]!) >>> 0 : null);
    switch (b[0]) {
      case 0:
        return 20;
      case 2: {
        const n = u16(2);
        return n === null ? null : 4 + 4 * n;
      }
      case 3:
        return 10;
      case 4:
        return 8;
      case 5:
        return 6;
      case 6: {
        const n = u32(4);
        return n === null ? null : 8 + (n & 0x7fffffff);
      }
      case 150:
        return 10;
      case 248: {
        const n = b.length >= 9 ? b[8]! : null;
        return n === null ? null : 9 + n;
      }
      case 251: {
        const n = b.length >= 7 ? b[6]! : null;
        return n === null ? null : 8 + 16 * n;
      }
      case 255:
        return 12;
      default:
        // 认不出的类型：整段吃掉（截图台不判协议，只画画面）。
        return b.length;
    }
  }

  /** 一帧整屏 Raw。 */
  private frame(): Uint8Array {
    const { width: w, height: h } = this;
    const bytesPer = this.pf.bpp / 8;
    const head = [0, 0, ...be16(1), ...be16(0), ...be16(0), ...be16(w), ...be16(h), ...be32(0)];
    const out = new Uint8Array(head.length + w * h * bytesPer);
    out.set(head);
    let at = head.length;
    for (let y = 0; y < h; y++) {
      for (let x = 0; x < w; x++) {
        const [r, g, bl] = colorAt(x, y, h);
        const px = (r << this.pf.rShift) | (g << this.pf.gShift) | (bl << this.pf.bShift);
        for (let k = 0; k < bytesPer; k++) {
          const shift = this.pf.bigEndian ? (bytesPer - 1 - k) * 8 : k * 8;
          out[at++] = (px >>> shift) & 255;
        }
      }
    }
    return out;
  }
}
