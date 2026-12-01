/**
 * 连拍比图（`run.mjs --repeat`）：两张截图是不是同一个画面。只比可视区里的图，不比流的 scrollTop。
 *
 * 为什么不逐字节比：消息流视口外那段占位（`.stream-skeleton-gap`）的高是估的，第二级精算（Worker）赶上哪几行随先后变（照设计）；
 * 视口外的估高变了，scrollTop 跟着变，视口里看见的不变——但占位高带小数，上面那几块会落到相邻的像素行上、边缘的抗锯齿差几级。
 * 这两样不算「同一份输入画出两种样子」。
 *
 * 判法：A 的每个像素在 B 里同位置上下左右 1px 之内找得到各通道差不过 `TOL` 的一个，B 对 A 也一样；找不到的像素数就是差几处。
 * 多一行字 · 换了颜色 · 挪了 2px 以上都找不到。尺寸不同 ⇒ `Infinity`。
 */
import { inflateSync } from "node:zlib";

/** 抗锯齿差几级以内算一样（同一处边缘两次光栅化差出来的）。 */
const TOL = 8;

/** 解一张 8 位、不隔行的 RGB / RGBA PNG（无头 Chromium 截的就是这样）⇒ `{ width, height, rgb }`（每像素 3 字节，透明通道丢掉）。别的格式 ⇒ 抛。 */
export function decodePng(buf) {
  let at = 8;
  let width = 0;
  let height = 0;
  let bpp = 0;
  const idat = [];
  while (at < buf.length) {
    const len = buf.readUInt32BE(at);
    const type = buf.toString("latin1", at + 4, at + 8);
    const data = buf.subarray(at + 8, at + 8 + len);
    if (type === "IHDR") {
      width = data.readUInt32BE(0);
      height = data.readUInt32BE(4);
      const [depth, color, , , interlace] = data.subarray(8);
      if (depth !== 8 || (color !== 2 && color !== 6) || interlace !== 0) {
        throw new Error(`PNG 格式解不了（位深 ${depth} · 颜色类型 ${color} · 隔行 ${interlace}）`);
      }
      bpp = color === 6 ? 4 : 3;
    } else if (type === "IDAT") idat.push(data);
    else if (type === "IEND") break;
    at += 12 + len;
  }
  const raw = inflateSync(Buffer.concat(idat));
  const stride = width * bpp;
  const cur = Buffer.alloc(stride);
  const prev = Buffer.alloc(stride);
  const rgb = new Uint8Array(width * height * 3);
  for (let y = 0; y < height; y++) {
    const base = y * (stride + 1);
    const f = raw[base];
    for (let i = 0; i < stride; i++) {
      const x = raw[base + 1 + i];
      const a = i >= bpp ? cur[i - bpp] : 0;
      const b = prev[i];
      const c = i >= bpp ? prev[i - bpp] : 0;
      let p = 0;
      if (f === 1) p = a;
      else if (f === 2) p = b;
      else if (f === 3) p = (a + b) >> 1;
      else if (f === 4) {
        const q = a + b - c;
        const pa = Math.abs(q - a);
        const pb = Math.abs(q - b);
        const pc = Math.abs(q - c);
        p = pa <= pb && pa <= pc ? a : pb <= pc ? b : c;
      }
      cur[i] = (x + p) & 0xff;
    }
    for (let px = 0; px < width; px++) rgb.set(cur.subarray(px * bpp, px * bpp + 3), (y * width + px) * 3);
    cur.copy(prev);
  }
  return { width, height, rgb };
}

/** `a` 里在 `b` 的近邻（±1px）里找不到的像素数。 */
function unmatched(a, b) {
  const { width: w, height: h } = a;
  let n = 0;
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) {
      const i = (y * w + x) * 3;
      let found = false;
      for (let dy = -1; dy <= 1 && !found; dy++) {
        const yy = y + dy;
        if (yy < 0 || yy >= h) continue;
        for (let dx = -1; dx <= 1 && !found; dx++) {
          const xx = x + dx;
          if (xx < 0 || xx >= w) continue;
          const j = (yy * w + xx) * 3;
          found =
            Math.abs(a.rgb[i] - b.rgb[j]) <= TOL &&
            Math.abs(a.rgb[i + 1] - b.rgb[j + 1]) <= TOL &&
            Math.abs(a.rgb[i + 2] - b.rgb[j + 2]) <= TOL;
        }
      }
      if (!found) n++;
    }
  }
  return n;
}

/** 两张截图（PNG 字节）差几处：0 ⇒ 同一个画面；尺寸不同 ⇒ `Infinity`。 */
export function picturesDiffer(pngA, pngB) {
  if (pngA.equals(pngB)) return 0;
  const a = decodePng(pngA);
  const b = decodePng(pngB);
  if (a.width !== b.width || a.height !== b.height) return Infinity;
  return Math.max(unmatched(a, b), unmatched(b, a));
}
